# XLQY 安装器／启动器（Installer + Launcher）与 Cloudflare Pages 分发设计

状态：设计稿（2026-11-15）。**Phase 1（内容模型与发布工具）、Phase 2（启动器 MVP）、Phase 3（Windows 真实游戏、Setup 模式、自更新、卸载）已在本地实现并通过 E2E**（见 §8）；正式发布尚未进行。

用户决定（2026-11-15）：目标平台**只有 macOS arm64 与 Windows x64**（不做 Linux、不做 Intel Mac；schema 的 `Platform` 枚举保持可追加）；blob 内含游戏 JSON 声明文件可接受，只要求清单／指针／密钥集使用 `schema/dist/dist.fbs` 的 FlatBuffers（Q2 关闭）；保持 Cloudflare Free、**不用 R2**（`base_urls` 仅作为通用镜像字段保留，Q3）；批准新建 dist Pages 项目，但部署稍后在 `build-host`（Cloudflare 凭据所在）上执行并复用现有域名（Q4）。下文涉及 Linux、macOS x64、R2 的段落为原始设计记录，以本段为准。
范围：桌面版（Electron 外壳 + Bevy→WASM 客户端 + 本机 Rust 权威服务端）的
下载、安装、更新、修复、卸载，以及以 Cloudflare Pages 充当 CDN 的发布系统。

相关现状文件：

- 桌面外壳：`desktop/electron/main.js`、`package.js`、`test_package.sh`
- 现有 Pages 网页版打包器（可复用）：另一个仓库（不在本仓库）
  （`docs/architecture.md`、`docs/runbook.md`、`schemas/{release,asset_pack,asset_registry}.fbs`、
  `public/_headers`、`.github/workflows/release.yml`）
- 数据边界规则：仓库 `AGENTS.md`、`docs/runtime-json-cutover.md`
- 无 JSON 服务门禁：`cargo test --release -p xlqy3-server --test runtime_json_ratchet`
  （由 `tools/check-web-release-regressions.sh` 调用）

---

## 0. 结论摘要（TL;DR）

| 决策点 | 建议 |
| --- | --- |
| 用户下载的东西 | 一个 **≤ 10 MiB 的 `XLQY-Setup`**（就是启动器本体的“安装模式”），类似 `ChromeSetup.exe` |
| 启动器技术 | **Rust 核心 + Tauri 2 UI**（不建议用 Electron 做启动器：实测 Electron 45.1.0 运行时 258 MB 未压缩、zstd-19 后 93.7 MB，超过 Pages 单文件 25 MiB 上限，做不成“小安装器”）。游戏本身仍是 Electron |
| CDN | 新建独立 Pages 项目（暂名 `xlqy-dist`，自定义域 `dl.example.com`），不与网页版 `play.example.com` 共用 20,000 文件额度 |
| 内容模型 | 文件级内容寻址 + **blob 包**：小文件按位置聚合、大文件按 FastCDC 切段，每个 blob 为 zstd 压缩、≤ 20 MiB、以 SHA-256 命名、永久不变 |
| 清单格式 | **FlatBuffers**（新 schema `schema/dist/*.fbs`），外包 Ed25519 签名信封；**CDN 上不出现任何 JSON 对象或 `.json` 路径** |
| 可变部分 | 只有两个小文件可变：`/v1/channels/<channel>.xsg`（渠道指针）与 `/v1/keys.xsg`（密钥集），均签名、带单调 `seq` |
| 更新 | 启动时检查；只下载本机缺少的文件／段落所在 blob；新版本在 staging 目录用硬链接复用未变文件，校验后翻转本地 `current` 指针；保留上一版本用于回滚 |
| 发布 | Rust 工具 `xlqy-dist`：构建清单 → 打包 blob → 签名 → 组装站点 → `wrangler pages deploy`（Direct Upload）→ 全量校验 → **单独一次部署翻转渠道指针** |
| 文件额度 | 首装约 200 个 blob；一次 0.9 GB 级内容更新约 55–60 个 blob；保留 50 个版本也只用约 4,000 个文件，远低于 20,000，**不需要分片多项目**（保留分片作为后备方案） |

---

## 1. 目标、非目标与平台

### 1.1 目标

1. 用户只下载一个小安装器（Chrome 式 bootstrapper），由它从 CDN 取回真正的启动器和游戏。
2. 首装、增量更新、断点续传（以 blob 为粒度）、校验、修复、卸载。
3. 启动器自更新；游戏更新（可选／强制）；稳定版与测试版渠道（`stable`／`beta`）。
4. 只用 Cloudflare Pages 静态托管，无自建 CDN、无动态服务器参与分发。
5. 端到端完整性：TLS 之外，所有内容由离线可控的 Ed25519 密钥签名链保护；CDN 被篡改也无法让客户端安装未签名内容。
6. 离线可玩：网络不可用时直接启动已安装版本。
7. 遵守仓库“服务端不得提供 JSON”的规则（见 §3.1）。

### 1.2 非目标

- 不做 P2P 分发、BitTorrent、自建对象存储。
- 不做实时热更新（游戏运行中替换资源）。更新只在下次启动生效。
- 不做 Steam 版分发（Steam 自带 depot 系统，见 `desktop/design.md`）。本设计的内容模型与 Steam build tag 计算方式兼容但不替代它。
- 不做二进制差分（bsdiff／`zstd --patch-from`）的首版实现；作为 Phase 5 可选优化。
- 不改变游戏规则、存档格式或网络协议。

### 1.3 平台矩阵

| 平台 | 构建位置（建议） | 启动器安装位置（按用户，无需管理员） | 游戏安装位置（默认） |
| --- | --- | --- | --- |
| macOS arm64（主力） | 本 Mac | `~/Applications/XLQY.app` | `~/Library/Application Support/XLQY Games/xlqy`（可改，见 §4.10） |
| macOS x64 | 本 Mac 交叉编译（`x86_64-apple-darwin`，Electron `--arch x64`） | 同上 | 同上 |
| Windows x64 | `win-test-host` 原生构建 | `%LOCALAPPDATA%\Programs\XLQY\` | `%LOCALAPPDATA%\XLQY\game\`（首装时可选其他文件夹或其他盘，装好后可移动，见 §4.10） |
| Linux x64 | `linux-build-host` 原生构建 | `~/.local/share/xlqy/launcher/` | `~/.local/share/xlqy/game/` |

WASM 客户端、`assets/`、`data/` 与平台无关，只构建一次，四个平台共享同一批 blob。
各平台私有的只有 Electron 运行时（约 90–120 MB 压缩后）与服务端二进制（约 7 MB 压缩后）。

### 1.4 签名／公证／Gatekeeper／SmartScreen

核心观察（Chrome 模式的最大好处）：**只有用户从浏览器下载的那个 Setup 文件会带“来自互联网”标记**
（macOS `com.apple.quarantine` 扩展属性；Windows Mark-of-the-Web `Zone.Identifier`）。启动器用自己的
HTTP 客户端下载并写入的文件不带这些标记，因此 Gatekeeper／SmartScreen 不会对游戏本体和后续更新弹窗。
需要“过检”的只有 Setup 一个文件。

| 平台 | 无付费证书时的体验 | 付费方案 | 结论 |
| --- | --- | --- | --- |
| macOS | arm64 代码至少要 ad-hoc 签名（链接器默认会做；`package.js` 已 `codesign --sign -`）。未公证的 Setup 被双击时，macOS 15+ 已取消“右键→打开”绕过，需到 **系统设置 → 隐私与安全性 → 仍要打开** 并输入密码。另一可行路径：提供终端一行命令 `curl -fsSL https://dl.example.com/install.sh \| sh`，curl 下载的文件不带 quarantine，不触发 Gatekeeper | Apple Developer Program（US$99/年）：Developer ID 签名 + `notarytool` 公证 + `stapler` | 内测阶段可不买；公开发行强烈建议购买。启动器要做 Hardened Runtime 以便公证 |
| macOS App Translocation | 带 quarantine 的 `.app` 若直接在“下载”目录运行，会被随机只读路径运行，**无法自更新** | — | Setup 不在原地自我安装，而是从 CDN 重新下载启动器到 `~/Applications`（见 §4.2），天然规避 |
| Windows | 未签名 exe：Edge/Chrome 可能提示“不常下载”；运行时 SmartScreen 显示“Windows 已保护你的电脑”→“更多信息”→“仍要运行”。下载器类小程序也更容易被杀毒软件启发式误报 | Microsoft **Artifact Signing**（原 Trusted Signing，2026-01 GA；**个人开发者仅限美国／加拿大**，组织范围更广）；或传统 OV 证书（2026-03-01 起公开信任代码签名证书有效期上限约 458 天）。EV 证书已不再“即时获得” SmartScreen 信誉，信誉随下载量累积 | 初期接受 SmartScreen 提示并在下载页给出图文说明；Setup 很少变动，便于积累信誉。误报时向 Microsoft Defender 提交样本 |
| Linux | 无系统级签名门槛；需 `chmod +x`。AppImage 依赖 FUSE2（部分新发行版需装 `libfuse2`） | 可选 GPG 签 `.tar.gz` | 无阻碍；提供 `.tar.gz` 与 AppImage 两种 |

> 我们对每个下载文件仍做 Ed25519 签名，平台签名只解决“操作系统是否信任启动器”，不承担内容完整性。

**用户决定（2026-11-15）：不买 Apple Developer、不做 Windows 代码签名，由用户自行放行。** 下载页需给出图文说明：

- macOS（Apple 芯片）：Setup 必须是**完整 ad-hoc 签名**（`tauri.conf.json` 的 `bundle.macOS.signingIdentity: "-"`；Tauri 默认的链接器签名未封装资源，
  带 quarantine 时可能显示“已损坏，无法打开”，没有“仍要打开”按钮，见 §4.1 Phase 0 实测）。用户流程：打开 `.dmg` → 把启动器拖入“应用程序” →
  双击，出现“未能验证……是否包含恶意软件”→ 点“完成” → **系统设置 → 隐私与安全性**，在底部点 **“仍要打开”** → 输入登录密码 → 再次确认“打开”。
  只需一次。备选：终端 `xattr -dr com.apple.quarantine /Applications/xlqy-launcher.app`（给高级用户）。
- Windows x64：浏览器可能提示“不常下载”→ 选“保留”；运行时 SmartScreen“Windows 已保护你的电脑”→ **“更多信息” → “仍要运行”**。
  per-user NSIS 安装不需要管理员（不出现 UAC）。

---

## 2. Cloudflare Pages 约束（2026-11-15 核实）

### 2.1 已核实的限制

| 项目 | 当前值 | 来源 |
| --- | --- | --- |
| 单文件大小 | **25 MiB** | [Pages limits](https://developers.cloudflare.com/pages/platform/limits/) |
| 每个站点（每次部署）文件数 | **Free 20,000**；付费（Pro/Business/Enterprise）**100,000**，需设置 `PAGES_WRANGLER_MAJOR_VERSION=4` | 同上 |
| Wrangler Direct Upload | 20,000 文件／25 MiB；拖拽上传 1,000 文件；Wrangler 只接受目录、不接受 zip | [Direct Upload](https://developers.cloudflare.com/pages/get-started/direct-upload/) |
| 总部署体积 | 官方页面**未列出**总大小上限 | Pages limits |
| 构建 | Free 500 次/月、1 并发、20 分钟超时（针对 Git 集成构建；我们用 Direct Upload，不跑构建） | Pages limits |
| 自定义域 | 每项目 Free 100 个 | Pages limits |
| `_headers` | 最多 100 条规则，每个 header 值 ≤ 2,000 字符 | Pages limits |
| `_redirects` | 2,000 静态 + 100 动态 | Pages limits |
| 项目数 | 每账户 100 个（新项目前 48 小时有限制） | Pages limits |
| Preview 部署 | 不限数量；分支别名 `<branch>.<project>.pages.dev` | Pages limits；Direct Upload |
| Range 请求 | **Pages 对 Range 请求返回 `200` 整个文件**，尚不支持 `206` | [Serving Pages](https://developers.cloudflare.com/pages/configuration/serving-pages/) |
| 压缩 | “whenever possible” 提供 gzip/Brotli；编码后响应带 `Content-Encoding` 与 `Cache-Control: no-transform` | Serving Pages |
| Content-Type | 总是附加 `Content-Type` 与 `X-Content-Type-Options: nosniff`，可用 `_headers` 覆盖 | Serving Pages |
| 缓存 | 资产缓存到下一次部署；每数据中心 TTL 一周（可能更早驱逐）；默认 `Cache-Control: public, max-age=0, must-revalidate`，总是带 `ETag`，支持 `If-None-Match`→`304`；自动走 Tiered Cache | Serving Pages |
| CORS | 默认 `Access-Control-Allow-Origin: *` | Serving Pages |
| Workers Static Assets（对照） | 每版本 Free 20,000／Paid 100,000 文件（Wrangler ≥ 4.34.0），单文件 25 MiB | [Workers limits](https://developers.cloudflare.com/workers/platform/limits/) |

### 2.2 条款风险（需用户知情）

Cloudflare 应用服务条款的 CDN 部分写明：非 Enterprise 客户必须使用特定付费服务
（举例“Developer Platform, Images, and Stream”）来通过 CDN 提供视频和其他大文件；若被认为在没有这些服务的情况下
提供视频或“disproportionate percentage of pictures, audio files, or other large files”，Cloudflare 可能限制访问
（[Service-Specific Terms](https://www.cloudflare.com/service-specific-terms-application-services/)；
[2023 条款更新说明](https://blog.cloudflare.com/updated-tos/)）。

Pages 属于 Developer Platform，但我们用的是 Free 计划，条款里“Paid Services”的措辞对 Free Pages 是否覆盖并不清晰。
现有网页版已经在同一项目中托管约 2.5 GiB 的资源包并稳定运行，但一个 3 GB 级游戏的大量下载流量属于更典型的“大文件分发”。

缓解（已纳入设计）：

1. 清单里的 blob URL 是**相对路径 + 镜像列表**（`base_urls`），客户端按顺序回退；由于内容靠签名而非来源保证，任何镜像都是安全的。
2. 后备镜像候选：Cloudflare R2（同属 Developer Platform、出口免费、有免费额度）、GitHub Releases。切换只需重新签发渠道指针中的 `base_urls`，无需发新安装器。
3. 若有付费计划（Workers Paid / Pages Pro），同时获得 100,000 文件额度与更明确的条款地位。见开放问题 Q3。

### 2.3 设计如何适配这些限制

| 限制 | 应对 |
| --- | --- |
| 25 MiB 单文件 | blob 硬上限 20 MiB（沿用现有 Pages 打包器的 20 MiB 不变量，留 5 MiB 余量）；Setup 文件必须 < 25 MiB（这是否定 Electron 启动器的硬理由之一） |
| 无 Range | 断点续传以 blob 为单位：失败只重下该 blob（≤ 20 MiB）；blob 目标大小 8–16 MiB，平衡重试代价与文件数 |
| 20,000 文件 | 只给 blob、清单、指针、Setup、少量 HTML；内容寻址去重；按保留策略 GC；预算见 §3.7 |
| 自动 gzip/Brotli | blob 已是 zstd，统一用 `_headers` 设为 `application/octet-stream`（非可压缩类型）；客户端对**传输解码后的字节**做 SHA-256，不依赖 `Content-Length`，进度按清单中的 `stored_length` 计算。发布校验步骤用 `Accept-Encoding: br, gzip` 实测确认没有二次压缩 |
| 部署即全量快照 | 每次部署都必须包含所有仍被保留版本引用的 blob；发布机保留本地 dist store（§6.3）。Wrangler 对已存在于项目中的相同内容文件只做哈希比对、不重复上传（现有网页版发布中观察到的行为，Phase 0 需再次实测并记录上传量） |
| 自定义域缓存层可能保留旧的“可变文件” | 现有 runbook 已记录：`play.example.com` 在 `_headers` 要求 no-cache 时 zone 缓存仍保留过 `game-bindings.js`。因此可变文件（渠道指针、密钥集）请求时附加随机查询参数（`?n=<random>`）绕过缓存键，并以签名中的单调 `seq` 防回放 |
| `_headers` 100 条 | 只用 6–8 条通配规则（§3.6） |

### 2.4 实测行为（2026-11-15，`xlqy-dist` 项目 + `dl.example.com`，小测试站点）

测试站点：`xlqy-dist` 构建的 3 个 blob（15,176,300 / 5,848,703 / 22 B）+ 清单 + `keys.xsg` + 渠道 `test`，一次性密钥（不是正式 release key）。
客户端：build-host 上的 Python `urllib`（无自动解压），探测最大 blob。命令与流程见 [`dist-deploy-runbook.md`](dist-deploy-runbook.md)。

| 项目 | 实测 |
| --- | --- |
| Content-Type | blob、清单、`keys.xsg`、渠道指针均为 `application/octet-stream`（`_headers` 生效），另带 `X-Content-Type-Options: nosniff`、`Access-Control-Allow-Origin: *` |
| 再压缩 | `Accept-Encoding: br, gzip` 请求 blob：**无 `Content-Encoding`**，`Content-Length` = 原文件 15,176,300，SHA-256 一致 ⇒ Pages 不对 `application/octet-stream` 二次压缩 |
| Range | `Range: bytes=0-1023` 与 `bytes=1000000-` 均返回 **`200` 全文件**（15,176,300 B），无 `Accept-Ranges` ⇒ 与文档一致，续传只能以 blob 为单位 |
| ETag / 304 | 有 `ETag`（32 hex，非内容 SHA-256）；`If-None-Match` → **`304`**，空体 |
| Cache-Control | blob：`public, max-age=31536000, immutable`；`keys.xsg`/渠道：`no-cache`；不存在的路径：`404`、`Cache-Control: no-store` |
| zone 缓存 | 首次与随机查询参数请求均为 `CF-Cache-Status: DYNAMIC`（Pages 资产不走 zone 缓存键）；`?n=<random>` 返回同一字节 |
| 新项目无部署时 | 自定义域返回 **`522`**（不是 404），首部署脚本需显式 `--first-deploy` 容忍 |
| 域名激活 | 附加域 + 创建 proxied CNAME 后约 2–3 分钟：`error/initializing` → `pending` → `active` |
| 本机解析器负缓存 | Mac（Tailscale 100.100.100.100）在建记录前查询过 `dl.example.com`，NXDOMAIN 按 SOA 最小值缓存 **1,800 s**；build-host 不受影响 |
| 上传量（部署 A，首次） | Wrangler `Uploaded 5 files`，预测新字节 21,026,989 B；build-host 网卡 tx 32,652,092 B（≈ 1.55×，base64 + TLS + 依赖安装），23.7 s（含首次 `pnpm dlx` 安装 35 个包） |
| 上传量（部署 B，翻转） | Wrangler **`Uploaded 1 files (5 already uploaded)`**，网卡 tx 161,529 B，10.5 s ⇒ 已存在的哈希不重传 |
| 增量与重跑 | 见 §6.4 实测 |

---

## 3. 内容模型

### 3.1 无 JSON 规则如何适用于更新清单

规则原文：生产服务端不得通过 HTTP、静态资源路由等返回 JSON 数据结构，所有结构化网络响应使用仓库生成的 FlatBuffers；
JSON 只允许用于声明、配置、构建输入与版本化存储，且服务端不得提供这些文件。

Pages 是我们的静态服务端，更新清单是结构化网络响应。**建议：清单、渠道指针、密钥集全部使用 FlatBuffers**，
放在 `schema/dist/` 下，由仓库内 `flatbuffers-rs` 生成 Rust 代码。理由：

1. 与规则字面和精神一致，无需为分发系统开例外；
2. 启动器核心是 Rust，现有构建链（`build_support/flatc.rs`）可直接生成；
3. 签名对象是精确字节，FlatBuffers 无“规范化 JSON”问题；
4. 现有网页版的 `release.fbs`／`asset_pack.fbs` 已证明这条路可行。

**需要用户确认的一点（Q2）**：安装包内容本身包含 JSON 文件——`data/` 下 1,508 个 `.json`（如 41 MB 的
`data/tasks/task_ir.json`）与 `assets/` 下的 `asset-registry.json`、`enemies/manifest.json` 等，它们是**本机服务端读取的声明／配置**，
属于规则允许的用途。设计上：

- 这些文件只以 **zstd 压缩的不透明 blob 字节**出现在 CDN 上，路径为 `/v1/blobs/..../<sha256>.xblob`，`Content-Type: application/octet-stream`；
  CDN 上**没有任何 `.json` 路径**，也没有 JSON 类型响应；
- 启动器不解析它们，只写盘；游戏的本机服务端按既有规则在本地校验版本后加载；
- 发布校验步骤增加门禁：站点目录中不得出现 `.json` 文件、`_headers` 中不得出现 `json` 内容类型。

建议在 `AGENTS.md` 补一句范围说明：“签名、压缩的安装镜像 blob 是不透明的分发字节，不是游戏数据响应；其中可以包含
本机进程读取的声明／配置文件，但分发索引必须是 FlatBuffers。” 若用户认为这仍然越界，替代方案是先把 `data/` 的运行时 JSON
在构建时转换为 FlatBuffers 再打包（工作量大，归入 runtime JSON cutover 的长期计划）。

### 3.2 实测规模（2026-11-15，本工作树）

| 组成 | 原始大小 | 文件数 | 压缩后（zstd） | 说明 |
| --- | --- | --- | --- | --- |
| `assets/` | 2.84 GiB（`du` 2,981,280 KiB） | 32,459 | **2,848,347,838 B ≈ 2.65 GiB**（`-3`） | 30,163 个 PNG，几乎不可压缩（`assets/enemies` 757 MB → 766 MB 字节仅省约 1%） |
| `data/` | 132 MiB | 1,577 | **6,844,079 B ≈ 6.5 MiB**（`-19`） | JSON 为主，压缩比约 20:1 |
| `assets/`+`data/` 合计 | 3,115,185,054 B ≈ 2.90 GiB | 34,036 | ≈ 2.66 GiB | 文件大小分布：< 64 KiB 28,371 个；64 KiB–1 MiB 5,208 个；1–20 MiB 456 个；> 20 MiB 1 个 |
| WASM 客户端 `client/dist-desktop` | 28 MiB（`.wasm` 29,417,236 B） | 3 | 7,323,803 B ≈ 7.0 MiB | **`.wasm` 本身就超过 25 MiB** |
| 服务端 `server/target/release/server`（macOS arm64） | 28,357,296 B | 1 | 7,321,994 B ≈ 7.0 MiB | |
| Electron 45.1.0 运行时（macOS arm64 `Electron.app`） | 258 MiB | — | 93,711,896 B ≈ 89 MiB（zstd-19）；120,087,586 B（gzip-6） | 平台私有 |
| **首装下载总量（单平台估算）** | ≈ 3.2 GiB 安装后 | ≈ 34,100 + Electron | **≈ 2.76 GiB（约 2.96 GB）** | 50 Mbps 约 8 分钟；10 MB/s 约 5 分钟 |

超过 25 MiB 的单文件：`data/tasks/task_ir.json`（41,395,045 B）与 `.wasm`（29,417,236 B）。接近上限的：
`assets/fonts/NotoSansCJK-Regular.ttc`（19,484,784 B）、`data/monsters/population_by_map.json`（17,987,773 B）。
因此**大文件切段是必需的**，不是可选优化。

真实更新规模参考：当前工作树相对 `HEAD` 已修改的 `assets/`+`data/` 文件为 **7,491 个、882,621,661 B（≈ 842 MiB，约占内容 28%）**
（主要是 Gemini 重生成的精灵图）。说明“一次内容更新”可能达到 0.9 GB 级、数千个文件，文件级去重收益明显，但不能假定更新总是很小。

其他与路径相关的实测：20,601 个文件路径含中文（如 `data/maps/苗疆竹林.xmap`）；无大小写冲突；`assets/`、`data/` 内无符号链接；
最长相对路径 94 字符。Electron.app 内部**有**框架符号链接（`Versions/Current`），清单必须支持符号链接条目。

### 3.3 三层对象

```
渠道指针 (mutable, 小)            /v1/channels/stable.xsg
   └─▶ 发布清单 (immutable, 内容寻址)  /v1/manifests/<sha256>.xsg     每个 product × platform × version 一个
          └─▶ blob (immutable, 内容寻址)  /v1/blobs/<aa>/<sha256>.xblob   被多个版本、多个平台共享
密钥集 (mutable, 极少变)            /v1/keys.xsg
```

- **Entry（文件条目）**：相对路径（`/` 分隔、NFC 规范化）、类型（文件／目录／符号链接）、权限位、原始大小、原始 SHA-256、段落列表。
- **Segment（段）**：`(blob_index, offset_in_decoded_blob, length)`。小文件 1 段；大文件多段。
- **Blob**：若干段原始字节顺序拼接后整体 zstd 压缩（solid stream），以**压缩后存储字节的 SHA-256** 命名；清单同时记录解压后长度与哈希。
  因为 Pages 不支持 Range，客户端总是下载整个 blob，所以 blob 内无需随机访问索引。

#### 切分规则

| 对象 | 规则 |
| --- | --- |
| 小文件（< 1 MiB） | 按 gameplay 局部性分组（复用 `xlqy-pages-deploy` 打包器的分组：地图随地图、UI 随界面、玩家按职业／性别、敌人按 `image_ref` 视觉族……），组内按路径排序拼入 blob，直到解压后 16 MiB 或压缩后 20 MiB |
| 中文件（1–8 MiB） | 单独成段，与同组文件拼入 blob |
| 大文件（> 8 MiB） | FastCDC 内容定义切段（min 512 KiB / avg 2 MiB / max 8 MiB），段级去重；`task_ir.json` 局部修改时只需重下变化的段 |
| 平台二进制、Electron 运行时 | 按平台独立分组，避免 Windows 用户下载 macOS 字节 |

确定性：同一输入必须产生同一组 blob（固定 zstd 版本与级别、固定排序、固定 CDC 参数），以保证重复发布幂等、去重稳定。

### 3.4 Schema 草案（FlatBuffers）

新文件 `schema/dist/dist.fbs`（名称、字段可在实现时细化）：

```fbs
namespace Xlqy.Dist;

enum Platform : ubyte { Any = 0, MacosArm64 = 1, WindowsX64 = 2 }   // 实现版：只支持两个平台，新平台只追加
enum Codec : ubyte { Raw = 0, Zstd = 1 }
enum EntryKind : ubyte { File = 0, Dir = 1, Symlink = 2 }
enum Product : ubyte { Game = 1, Launcher = 2 }

table Blob {
  sha256:[ubyte] (required);        // 32 bytes, of the stored (compressed) bytes; also the URL name
  stored_length:ulong;
  decoded_length:ulong;
  decoded_sha256:[ubyte];
  codec:Codec = Zstd;
}

struct Segment { blob_index:uint; offset:ulong; length:ulong; }

table Entry {
  path:string (required);           // NFC, '/'-separated, relative, validated
  kind:EntryKind = File;
  mode:ushort = 420;                // 0644; 0755 for executables
  size:ulong;
  sha256:[ubyte];
  segments:[Segment];
  link_target:string;               // Symlink only; must resolve inside the tree
}

table LaunchSpec { executable:string (required); args:[string]; }

table ReleaseManifest {
  format_version:uint = 1;
  product:Product;
  platform:Platform;
  version:string (required);        // display, e.g. "0.3.1"
  build_seq:ulong;                  // strictly increasing per product; ordering key
  source_commit:string;
  protocol_tag:[ubyte];             // same digest as the Steam build tag (schema + staged content)
  save_schema_version:uint;
  min_launcher_build_seq:ulong;     // launcher must be at least this to install
  launch:LaunchSpec;
  blobs:[Blob] (required);
  entries:[Entry] (required);
  install_size:ulong;
  created_unix:ulong;
}

table ChannelEntry {
  product:Product;
  platform:Platform;
  build_seq:ulong;
  version:string;
  manifest_sha256:[ubyte] (required);
  manifest_length:ulong;
  mandatory_min_build_seq:ulong;    // older installs must update before launch (online play only, §5.3)
  rollout_permille:ushort = 1000;
}

table ChannelPointer {
  channel:string (required);        // "stable" | "beta"
  seq:ulong;                        // strictly increasing; client rejects <= last seen
  issued_unix:ulong;
  expires_unix:ulong;               // soft expiry: warn, never block offline play
  base_urls:[string];               // mirrors, tried in order
  entries:[ChannelEntry] (required);
}

table KeyRef { key_id:[ubyte]; ed25519_public:[ubyte]; not_after_unix:ulong; }
table KeySet { version:ulong; release_keys:[KeyRef] (required); threshold:ubyte = 1; }

table Signature { key_id:[ubyte] (required); ed25519:[ubyte] (required); }
table Signed {
  payload_type:string (required);   // "xlqy.dist.manifest.v1" | "...channel.v1" | "...keyset.v1"
  payload:[ubyte] (required);       // nested FlatBuffer bytes
  signatures:[Signature] (required);
}
root_type Signed;
file_identifier "XDS1";
```

签名消息为 `"XLQY-DIST-SIG-v1\0" || payload_type || "\0" || payload`（域分离，防止跨类型重放）。
一个渠道指针同时列出所有 product × platform，**一次写入即可原子切换整个渠道**。

### 3.5 密钥管理（TUF-lite）

| 角色 | 存放 | 用途 |
| --- | --- | --- |
| Root key（2 把，任一有效） | 离线：加密存储（如 `age` 加密文件）于离线介质 + 密码管理器；**不进任何仓库、CI 或发布机常驻目录** | 只签 `keys.xsg`（授权／吊销 release key）。公钥编译进启动器 |
| Release key | 发布机本地 `~/.config/xlqy-release/release-ed25519.key`（目录 700、文件 600，与 `~/.config/xlqy-cloudflare/` 同样约定），可选放 macOS Keychain | 签清单、渠道指针 |

- 启动器内置 2 个 root 公钥，便于轮换（旧 root 签发新 root 的过渡发布）。
- release key 泄露：用 root 签新 `keys.xsg` 吊销旧 key（`seq` 增加），所有客户端下次检查即拒绝旧 key 签的指针与清单。
- 启动器持久化“最后见到的 `keys.version` 与每个渠道的 `seq`”，拒绝回退（防回放／降级攻击）。
- Cloudflare API token 仍只在 `~/.config/xlqy-cloudflare/`；签名密钥与部署凭据分离，拿到 Cloudflare token 也无法让客户端接受恶意内容。

### 3.6 站点布局与 `_headers`

```
dl.example.com/
  index.html                       下载页（检测平台，给出 Setup 链接与 Gatekeeper/SmartScreen 说明）
  install.sh                       macOS/Linux 终端一行安装（可选）
  setup/XLQY-Setup-macos-arm64.zip / -macos-x64.zip / -windows-x64.exe / -linux-x64.tar.gz / .AppImage
  setup/<file>.xsg                 Setup 的签名（供 install.sh 校验）
  v1/keys.xsg
  v1/channels/stable.xsg  beta.xsg
  v1/manifests/<sha256>.xsg
  v1/blobs/<aa>/<sha256>.xblob     <aa> = 哈希前两位 hex（便于本地 store，Pages 本身无需）
  _headers
```

```
/v1/blobs/*
  Cache-Control: public, max-age=31536000, immutable
  Content-Type: application/octet-stream
/v1/manifests/*
  Cache-Control: public, max-age=31536000, immutable
  Content-Type: application/octet-stream
/v1/channels/*
  Cache-Control: no-cache
  Content-Type: application/octet-stream
/v1/keys.xsg
  Cache-Control: no-cache
  Content-Type: application/octet-stream
/setup/*
  Cache-Control: public, max-age=300
  Content-Type: application/octet-stream
  Content-Disposition: attachment
```

### 3.7 去重、增量与 GC；文件额度量化

**增量规划（客户端）**：对目标清单中每个 Entry，若本机已安装版本有同 `(path 或任意 path, sha256)` 的文件则复用；
否则需要它的各段。对缺失段，计算覆盖它们的 blob 集合（多数段只在一个 blob 中；若在多个 blob 中，贪心选“需要字节/blob 大小”比最高的）。
复用按**内容哈希**而非路径，因此改名、移动不会触发下载。

**增量打包（发布端）**：新版本中凡已存在于任一保留 blob 中的文件／段直接引用旧 blob；只有**新内容**打进新 blob。
因此一次更新的新 blob 基本只含变化的字节，没有 Range 也不会浪费下载。

**碎片与压实（compaction）**：长期来看，全新安装需要从很多历史 blob 中取字节，部分 blob 里有已被替代的字节。
定义全新安装效率 = 需要字节 / 下载字节。低于 85% 时发布端重新打一套 base blob（压实）。压实不影响老用户（他们按哈希复用本地文件，不下载），
只是多占文件额度。

**GC**：每次部署只放“保留集”引用的 blob。保留集 = 所有渠道当前版本 + 每个 product×platform 最近 N 个 stable 版本（建议 N=10）+ 最近 5 个 beta。
被移出的 blob 仍存在于旧部署快照中（Pages 部署不可变），不影响已在下载中的客户端（指针翻转前后的重叠窗口由保留集覆盖）。
更老版本的用户会被要求整体更新到当前版本（他们本机内容按哈希复用，只下载差异）。

**额度估算**：

| 项目 | blob 数（≈ 存储字节 / 15 MiB 平均） |
| --- | --- |
| 共享 base（assets+data+WASM，≈ 2.66 GiB） | ≈ 185 |
| 每平台 Electron 运行时 + 服务端（≈ 96 MiB） | ≈ 7 × 4 = 28 |
| 一次 0.9 GB 级内容更新（参照当前 842 MiB 实测差异，PNG 几乎不可压缩） | ≈ 57 |
| 一次只改代码的更新（WASM + 4×服务端 ≈ 35 MiB） | ≈ 4–6 |
| 一次 Electron 升级（4 平台） | ≈ 28 |

保守假设保留 50 个版本、每版都是 0.9 GB 内容更新：185 + 28 + 50×(57+6) ≈ **3,400 个 blob**；加上清单（50×5）、2 次压实（2×213）
≈ **4,100 个文件**，约为 Free 上限 20,000 的 20%。存储字节约 50 GB（Pages 未公布总大小上限，见 Q3 风险）。

**分片后备（目前不需要）**：若未来超过 20,000，按 blob 哈希首字节分到多个 Pages 项目（`xlqy-dist-0..3`，域名 `dl0..3.example.com`），
清单的 Blob 增加 `shard:ubyte`，渠道指针的 `base_urls` 变为按 shard 的二维表。100 项目上限下理论容量 2,000,000 文件。
更简单的替代是升级付费计划获得 100,000 文件。

### 3.8 增量策略的后续优化（Phase 5，可选）

- `zstd --patch-from=<旧文件>` 对 WASM、服务端、`task_ir.json` 生成“前一版本→本版本”的补丁 blob；清单为 Entry 增加
  `patches:[(base_sha256, blob_index, offset, length)]`，客户端有对应旧文件时优先用补丁，否则回退段落下载。
- 只在实测收益显著（例如补丁 < 段落下载量的 30%）时启用。

---

## 4. 安装器／启动器

### 4.1 技术选型：诚实的体积对比

| 方案 | 下载体积 | 优点 | 缺点 |
| --- | --- | --- | --- |
| Electron 启动器 | **实测**：Electron 45.1.0 运行时 macOS arm64 258 MiB 未压缩，zstd-19 89 MiB，gzip 115 MiB；加 UI 后安装包约 90–120 MB | 与游戏同技术栈 | 不是“小安装器”；**超过 Pages 25 MiB 单文件上限**，Setup 自身也要分片下载，失去意义 |
| **Tauri 2（Rust + 系统 WebView）** | **Phase 0 实测**（hello-world，见下表）：macOS arm64 `.dmg` **1.38 MiB**（`.app` 3.0 MiB）；Windows x64 NSIS **1.08 MiB**、MSI 1.53 MiB。Linux 不做（Q6），未测 | UI 仍是 HTML/JS（与游戏 UI 技能相通）；核心逻辑 Rust，与发布工具共享 crate；可签名／公证 | Windows 依赖 WebView2（Win10/11 基本已预装；NSIS 可在安装时引导，但**裸 exe 缺 WebView2 时只弹英文 “Error” 框且不退出**，需自查，见下）；Tauri 自带 updater 使用 JSON 清单（**不用**，自研更新） |
| 纯 Rust 原生 UI（egui/iced） | 估计 5–10 MB（含 1–3 MiB 中文字体子集） | 无系统 WebView 依赖，三平台一致 | UI 开发体验差；中文输入法、可访问性、高 DPI 需自己处理 |
| 混合：Rust 小 stub + Electron 启动器 UI | stub 2–5 MB；之后下载 ≈ 90 MB Electron（与游戏共享运行时） | UI 用 Electron | 两套更新路径；首次启动仍需先下 90 MB 才有完整 UI；复杂度最高 |

**建议：Tauri 2。** 若用户坚持 Electron（Q1），采用最后一种混合方案，而不是直接分发 Electron 启动器。

#### Phase 0 实测：Tauri 2 hello-world（2026-11-15/16）

骨架在 `launcher/`（独立 Cargo workspace，crate `xlqy-launcher`；UI 是 `launcher/ui/` 下的纯 HTML/CSS/JS，无框架、无 Node 构建步骤，
`withGlobalTauri` 直接调用 `window.__TAURI__.core.invoke`）。一个窗口、中文标题与文案、`<progress>` 进度条、一个按钮（模拟安装进度）。
release profile：`opt-level="s"`、`lto=true`、`codegen-units=1`、`panic="abort"`、`strip=true`。tauri 2.12.5、tauri-cli 2.12.4、Rust 1.98，
依赖树约 280 个 crate。

| 产物 | macOS arm64（本 Mac，macOS 26.6.2） | Windows x64（win-test-host，Win11 26200，WebView2 157） |
| --- | --- | --- |
| 可执行文件（stripped） | 3,151,504 B（3.0 MiB） | 3,182,080 B（3.0 MiB） |
| `.app` 目录 | 3.1 MiB（exe + 88 KiB `icon.icns` + `Info.plist`）；`ditto` zip 1,388,293 B（1.32 MiB） | — |
| `.dmg`（UDZO） | **1,445,702 B（1.38 MiB）** | — |
| NSIS `-setup.exe`，`downloadBootstrapper`（默认） | — | **1,129,665 B（1.08 MiB）** |
| NSIS，`embedBootstrapper` | — | 2,920,437 B（2.79 MiB，+1.7 MiB） |
| NSIS，`offlineInstaller` | — | 219,040,014 B（208.9 MiB，**超过 Pages 25 MiB 上限，不可用**） |
| MSI（WiX 3.14，zh-CN） | — | 1,609,728 B（1.53 MiB） |
| 安装后占用 | — | `%LOCALAPPDATA%\xlqy-launcher\`：exe 3,182,080 B + `uninstall.exe` 81,524 B；HKCU 卸载项 `EstimatedSize=3186 KB` |
| 冷启动到页面 JS 完成（自检） | 1.7 s，峰值 RSS 97 MiB（仅主进程；WebKit 子进程另计） | 已安装版 4.3 s（含 WebView2 首次建用户数据目录） |
| 首次 release 构建 | 2 min（含依赖；之后改代码约 40 s） | 3 min 56 s（含依赖）；改 config 后约 1.5–1.8 min |

**CJK 渲染（无界面自检）**：`xlqy-launcher --selftest <dir>` 以隐藏窗口启动（macOS 另设 `ActivationPolicy::Accessory`，无 Dock 图标、不抢焦点），
页面用与 UI 相同的系统字体栈（`system-ui, -apple-system, "PingFang SC", …, "Microsoft YaHei UI", …`，**不打包字体**）把
“仙侣奇缘启动器龍鳳”逐字画到 canvas，检查每字有墨迹、宽度为全角（≥ 40px@48px）、9 字位图两两不同且不同于未分配码位 U+0378 的 `.notdef`，
并把样张 PNG 与报告写入 `<dir>`。结果：macOS WKWebView（宽 46.9px）与 Windows WebView2/Edge 157（宽 48.0px）均 **PASS 9/9**；
Windows 在“直接运行 exe”和“NSIS 静默安装后运行”两种情况下都通过。没有截取任何桌面画面。

**签名状态（用户决定：不买 Apple Developer、不做 Windows 代码签名）**：

- macOS：Tauri 默认只有链接器 ad-hoc 签名，`.app` **未封装资源**（`codesign --verify --deep --strict` 报
  “code has no resources but signature indicates they must be present”），带 quarantine 时可能被报“已损坏”。已在 `tauri.conf.json` 设
  `bundle.macOS.signingIdentity: "-"`，打包时做完整 ad-hoc 签名（hardened runtime，`Sealed Resources version=2`，`--verify --strict` 通过）。
  带 quarantine 的副本 `spctl -a -t exec` 结果为 `rejected`、`syspolicy_check distribution` 报 “Notary Ticket Missing”，属预期，走 §1.4 的“仍要打开”流程。
- Windows：`Get-AuthenticodeSignature` 为 `NotSigned`；带 MOTW 时走 SmartScreen“更多信息 → 仍要运行”。

**WebView2 行为**：

- NSIS `downloadBootstrapper`：安装脚本先读 `HKLM\…\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-…}` / `HKLM` / `HKCU` 的 `pv`，
  已装则跳过；未装才用 `NSISdl` 从 `go.microsoft.com/fwlink/p/?LinkId=2124703` 下载 `MicrosoftEdgeWebview2Setup.exe` 并 `/silent /install`，
  **下载失败则中止安装**。测试机已装 WebView2 157：`/S` 静默安装 1.7 s、静默卸载 1.4 s、无残留。
- `embedBootstrapper` 多 1.7 MiB，安装时仍需联网（bootstrapper 在线拉运行时）；`offlineInstaller` 209 MiB，不适合本方案。
- **裸 exe（Chrome 式 Setup 的形态）缺 WebView2**：用 `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` 指向空目录模拟，进程弹出标题为 “Error” 的英文对话框且不退出
  （由自检 60 s 超时以退出码 2 结束）。因此 Phase 2/3 的 Setup 必须在建窗口前用 Rust 自查 WebView2（同上注册表 `pv`），缺失时用原生中文
  对话框提示并下载 bootstrapper（或改发 NSIS 形态的 Setup，让安装器负责 WebView2）。

**工具链备注**：Tauri CLI 用 `cargo install tauri-cli --version ^2 --locked` 安装（Mac 与 Windows 都是；Windows 编译 7 min 36 s），未用 Node/pnpm。
`cargo tauri build` 首次在 Windows 上从 GitHub 下载 NSIS 3.13、`nsis_tauri_utils.dll`、WiX 3.14（校验哈希后缓存）；CI 需能访问 GitHub 或预置缓存。
`icons/` 里是旧图标，只给开发构建用；发布脚本用 `tauri.app-icon.json` 换成 `app-icon/out/` 里的新图标（不进仓库，见 `tools/app_icon/README.md`），缺文件就停。自更新后启动器会通知 Windows 重读图标。`tauri.conf.json` 是构建输入，符合仓库 JSON 规则；启动器不提供任何网络服务。

代码结构：

```
dist/                        独立 Cargo workspace（Phase 1 已实现）
  crates/xlqy-dist-core/     schema 生成代码、签名信封、密钥文件、Entry 计算、FastCDC、blob 打包、增量复用、站点组装与校验
                             （launcher 与发布工具共用；Phase 2 在此加入下载器、安装事务）
  crates/xlqy-dist/          发布 CLI `xlqy-dist`（keygen/keyset/build/sign/channel/assemble/verify）
launcher/                    Tauri 2 启动器，独立 Cargo workspace（Phase 0 骨架已建；Phase 2 依赖 dist/crates/xlqy-dist-core）
  crates/xlqy-launcher/      Tauri 2 应用（Cargo.toml、tauri.conf.json、src/main.rs、icons/）
  ui/                        纯 HTML/CSS/JS，无框架、无构建步骤（需要时再引入 pnpm）
schema/dist/dist.fbs         由 build_support/flatc.rs 的 generate_schema() 经 flatbuffers-rs 生成 Rust 代码
```

### 4.2 Chrome 式安装流程

```
用户下载 XLQY-Setup (≈5 MB, 带 quarantine/MOTW)
   │ 双击（macOS: 可能需“仍要打开”；Windows: 可能需“仍要运行”）
   ▼
Setup 模式（就是启动器二进制，检测到自己不在安装位置）
   1. 取 keys.xsg、channels/stable.xsg → 校验签名
   2. 选择安装目录（默认见 §1.3；“更改…”打开系统文件夹选择框），检查位置与剩余空间（§4.10）
   3. 从 CDN 下载 Launcher 清单与 blob → 写入启动器安装位置（全新字节，无 quarantine/MOTW）
   4. 创建快捷方式／开始菜单／.desktop、卸载注册（Windows HKCU Uninstall 键）
   5. 启动已安装的启动器 `--continue-install <dir>` 并退出
   ▼
已安装启动器
   6. 下载 Game 清单与 blob → staging → 校验 → 翻转 current
   7. 显示“开始游戏”
```

Setup 不复制自身，而是重新下载启动器，代价约 5 MB，换来：无 App Translocation、无 quarantine 继承、
无 SmartScreen 对已安装启动器的二次拦截。

**完整版（启动器 build 3 起）**：Setup 旁边（Windows）或包内（macOS `Contents/Resources`）带 `xlqy-payload/`（站点子集，逐字节相同）时，
第 1、3、6 步改为从 payload 读取：链按同样的 root/签名/防回放规则验证，blob 只在 SHA-256 与已签名清单一致时播种下载缓存，其余照常从网络取；
游戏由 Setup 进程自己安装，然后启动已安装的启动器（普通模式）。详见 [`offline-bundle.md`](offline-bundle.md)。

### 4.3 UI 流程

1. 首页：当前版本、渠道（stable/beta 开关，beta 需确认）、“开始游戏”、“检查更新”、设置。
2. 安装／更新进度：总字节、已下载、速度、剩余时间、当前阶段（下载／校验／安装）、暂停／继续。
3. 设置：游戏目录（只读显示）+“移动游戏目录…”（§4.10）、“卸载”（§4.8）、并发数、限速、渠道、“验证并修复”、“打开日志目录”。
   Setup 窗口不再自动开始：先显示安装位置（默认值）和“更改…”，检查通过后点“安装”。
4. 错误页：明确原因（网络、磁盘空间、权限、签名失败、杀毒拦截）和可操作建议；签名失败**绝不提供“仍然安装”**。
5. **查看日志 / 复制日志**（启动器 build 5，2026-11-20；用户：“下次出问题我就可以让这个用户 copy 这些 error”）：
   - 主窗口页脚始终有“查看日志”（Setup 模式也在，检查失败／离线／出错时同样可用）；出错或离线时状态下方显示“日志文件：<路径>”和“复制日志”“查看日志”快捷按钮。
   - 面板：诊断头（启动器版本与 build、已装游戏版本与 build、渠道、系统名与版本、CPU 架构、安装位置、主源／备用源镜像、日志文件位置、当前错误）+ 启动器日志最后 500 行（不足时补上轮转的 `launcher.log.1`）+ 游戏（Electron）日志 `xlqy.log` 最后 500 行（存在时），新的在下，错误红色、重试／警告黄色。
   - 按钮：“复制日志”（Rust 端 `tauri-plugin-clipboard-manager` 写纯文本；失败时页面用 `navigator.clipboard` / `execCommand` 兜底，再失败提示手动选中复制）、“打开日志文件夹”（Finder / Explorer）、“关闭”（Esc 也可）。
   - 可以直接贴到 QQ 群：用户目录换成 `~`（macOS）／`%USERPROFILE%`（Windows，不区分大小写、两种斜杠）；`token=`、`key=`、`signature=`、`Authorization`、Bearer、96 位以上十六进制（如 Ed25519 签名）、40 位以上大小写数字混合的 base64 串都替换为 `<redacted>`；64 位 SHA-256 摘要保留（公开内容 id，便于排查）。
   - 代码：`launcher-core/src/diagnostics.rs`（`collect` / `build` / `Redactor`，单元测试），`xlqy-launcher` 命令 `get_diagnostics` / `copy_logs` / `open_log_folder`；无窗口时 `xlqy-launcher cli logs [--root R]` 输出同样的文本。
   - 原生失败框（WebView2 安装失败、卸载失败）末尾加“日志文件：<路径>”；CLI 失败在 stderr 多打一行 `log_file=`。
   - 自测：`xlqy-launcher --selftest` 打开面板、检查诊断头字段、点“复制日志”后读回剪贴板逐字比对（之后恢复原剪贴板内容）、检查没有用户目录、关闭面板，以及出错状态显示日志路径与快捷按钮（`run_e2e.sh` 的 UI 自测会一起跑）。
   - 顺带修复：系统语言为英文且未选择界面语言时，页面静态文字（“验证并修复”等）原来不会翻译。

### 4.4 下载器

- HTTP/2 客户端（`reqwest` + `rustls`，证书用系统信任库 `rustls-platform-verifier`，以兼容企业代理根证书）；默认并发 6 个 blob。
- 每个 blob：下载到 `staging/blobs/<sha>.part`，边下边 SHA-256；完成后比对清单 `sha256` 与 `stored_length`，通过则改名 `<sha>.xblob`。
- 断点续传：Pages 无 Range（2026-11-20 复测线上 blob/清单：`Range: bytes=0-99` 仍回 `200` 全文件），续传粒度为 blob。进程重启后扫描已完成 blob，只补缺失。
  启动器 build 3 起，同一次运行内失败的 blob 保留 `.part` 并以 `Range: bytes=<n>-` 重试：镜像回 206（且 `Content-Range` 起点一致）就续传，回 200 就从 0 重来（Pages 即此情况），
  所以将来支持 Range 的镜像（如国内对象存储）无需再改启动器。
- 重试：指数退避（1s, 2s, 4s… 上限 60s，加抖动），每 blob 最多 8 次；之后切换下一个 `base_urls` 镜像。build 5 起分主源／备用源两层并按主机冷却，不再整体降级（§4.9.1）。连续错误时整体暂停并提示。
- 解压：zstd 流式解压，限制解压长度等于 `decoded_length`（防压缩炸弹），并校验 `decoded_sha256`，然后按段写出文件。
- 每个文件完成后校验 `Entry.sha256`。
- 磁盘：开始前检查 `可用空间 ≥ 待下载 blob 字节 + 新文件字节 + 10% 余量`；blob 解出后即删除，峰值缓存不超过并发数 × 20 MiB + 未完成 blob。

### 4.5 安装事务：staging + 原子切换 + 回滚

安装目录：

```
<GameRoot>/
  versions/<build_seq>/          完整、只读的一份游戏树
  staging/<build_seq>/           正在构建的新版本
  staging/blobs/                 下载缓存
  state/installed.xst            本地状态（FlatBuffers，版本化）：current、previous、已知 seq、keys.version
  state/install.journal          事务日志，崩溃恢复用
  logs/
```

步骤：

1. 写 journal：`begin <target>`。
2. 对未变化文件，从 `versions/<current>/` **硬链接**到 `staging/<target>/`（APFS 上优先 `clonefile` 写时复制；文件系统不支持硬链接时，如 exFAT/FAT32，回退复制并重新计算空间需求）。文件设为只读，避免游戏原地写坏共享 inode。
3. 下载并写出变化文件；创建目录与符号链接（目标必须留在树内）；设置可执行位。
4. 全量校验 staging 树（大小 + 哈希；未变化的硬链接文件可只验大小与 inode）。
   校验通过后，把所有声明了网格的精灵图集（怪物/NPC/宠物/召唤物、坐骑、玩家衣服特效）解码一次，每张图集写成一个 zstd 压缩的 XSF 帧包（`.xsp`，帧全局去重），写到 `content/assets/xsf/`（进度阶段「正在优化图片」，可取消，失败只记日志、不影响安装；旧版启动器留下的 `content/assets/split/` 同时删除；见 [desktop-smoothness.md](desktop-smoothness.md)「安装时把精灵图集转成 XSF 帧包」）。装好以后的检查见 [desktop-smoothness.md](desktop-smoothness.md)「图片包的检查」。同一阶段随后把地图图片（`assets/tiles/`、`assets/img/` 下的地面瓦片和地图物件 PNG）按目录预解码成地图包，写到 `content/assets/xsm/`（见 desktop-smoothness.md「安装时把地图图片预解码成地图包」）；
5. `rename(staging/<target>, versions/<target>)`。
6. 原子写 `installed.xst`（写临时文件 → fsync → rename）：`current = target, previous = old`。这是**唯一的提交点**。
7. journal `commit`；后台清理：保留 `previous` 一份，更老且未被占用的版本删除。

崩溃恢复：启动时若 journal 有未提交事务，丢弃 `staging/<target>`（保留已下载 blob 以便续传）；`installed.xst` 未变即仍指向旧版本。

回滚：设置里“回到上一版本”只是把 `current` 改回 `previous`（同时恢复存档备份，见 §5.3）；或渠道发布更高 `seq` 的指针指向旧 `build_seq`（服务端侧回滚，§6.5）。

平台注意：

- Windows：从不覆盖正在运行的文件（新版本在新目录）；启用长路径（`\\?\` 前缀）；Unicode 路径用宽字符 API。
- 路径规范：清单路径一律 NFC；发布工具拒绝 `..`、绝对路径、盘符、保留名（`CON`、`NUL`…）、尾随点或空格、大小写冲突（Windows/macOS 默认不区分大小写）。
- macOS：游戏 `.app` 按构建原样字节安装，签名封印保持一致。

### 4.6 游戏包结构调整（建议，Phase 1 的小改动）

当前 `package.js` 把 `data/`、`assets/` 放进 `XLQY.app/Contents/Resources`，3 GB 都在代码签名封印内。建议：

- `versions/<n>/app/XLQY.app`（或 Windows/Linux 的 `XLQY/` 目录）：只含 Electron + `main.js` asar + `bin/server` + `client/`。
- `versions/<n>/content/{data,assets}`：内容树。
- `main.js` 的 `resourcePaths()` 增加 `--xlqy-content=<dir>`（或环境变量 `XLQY_CONTENT_DIR`），未提供时退回现有 `process.resourcesPath` 行为，`test_package.sh` 保持可用。

**已实现（2026-11-15）**：

- `desktop/electron/content.js`（纯 Node，`pnpm test` 22 个 AAA 单元测试）：内容根目录解析与校验、静态文件安全查找。
  - 来源优先级：`--xlqy-content <dir>` 或 `--xlqy-content=<dir>`（相对路径按工作目录解析）→ 环境变量 `XLQY_CONTENT_DIR` → 包内布局
    （全合一包 `Resources/`，开发模式为仓库根）。显式指定但无效时**不回退**包内布局，直接报错。
  - 必需且可读：`data/`、`assets/`、`assets/asset-registry.json`、`data/tasks/task_ir.json`。校验后取 `realpath`。
    失败时显示中文错误框（“游戏内容目录不完整：…／缺少 …／请在启动器中选择‘验证并修复’…”；app-only 包未给内容时为“未找到游戏内容…请通过启动器启动游戏”），以退出码 1 退出，不启动服务端。
    `XLQY_HIDE_WINDOW=1`（自动化）时只写 `[shell] startup failed: …` 日志、不弹模态框。
  - 本机服务端：`--data <content>/data`，`XLQY_ASSETS=<content>/assets`（服务端早已用这两个入口，无需改服务端）。
  - `http://xlqy.local/assets/*` 从 `<content>/assets` 提供；`/xlqy-bevy-native/*` 仍从包内 `client/`。规则不变并加固：拒绝 `..`、绝对路径、`:`（盘符／NTFS 流）、NUL、畸形百分号编码、
    尾随 `/`；任何 `.json`（含大小写、Windows 尾随点／空格别名）一律 404；`realpath` 后仍须在根内（符号链接逃逸与指向 JSON 的符号链接均拒绝）；只提供普通文件。
- `package.js --app-only --server <bin> --client <dist> --out <dir> [--no-content]` 输出启动器布局（全合一模式保持不变，供本地开发）：

  ```
  <out>/app/XLQY.app/                       macOS arm64（ad-hoc 签名；Contents/Resources/{app.asar,bin/server,client/}，无 data/assets）
  <out>/app/XLQY/                           Windows x64（XLQY.exe、resources/{app.asar,bin/server.exe,client/}）
  <out>/content/data/                       内容（APFS 上为写时复制克隆，否则普通复制；--no-content 跳过）
  <out>/content/assets/
  ```

  `xlqy-dist build ... --input app=<out>/app --input content=<out>/content --launch app/XLQY.app/Contents/MacOS/XLQY`
  （Windows：`--launch app/XLQY/XLQY.exe`）。也可不复制内容，直接 `--input content/data=<repo>/data --input content/assets=<repo>/assets`。
  启动器启动时追加 `--xlqy-content=<versions/<n>>/content`（建议绝对路径），清单 `launch.args` 留空。
  实测（本 Mac）：该布局 `xlqy-dist build` 35,061 条目、192 blob、存储 2,482,621,537 B，98 s，峰值 RSS 1.8 GB；app 部分 307 MB。
- `test_package.sh <全合一 XLQY.app> [<app-only XLQY.app> <content>]`：原两个阶段不变；第三阶段检查 app-only 包无 `data/`、`assets/`，
  无内容／内容不完整时以中文错误退出且不启动服务端，再把内容克隆到含中文与空格的外部目录，分别经 `--xlqy-content` 与 `XLQY_CONTENT_DIR`
  跑同样的登录、进地图、保存、退出游戏断言，并核对服务端进程的 `--data` 与 `XLQY_ASSETS` 指向外部目录。

好处：日后 Developer ID 签名／公证只覆盖约 100 MB 代码而不是 3 GB；内容与代码清单条目更清晰。
（硬链接复用意味着内容放 `.app` 外或内都能增量，这一步主要是签名与 Gatekeeper 评估成本的考虑。）

### 4.7 启动游戏、离线启动、运行检测

- 启动：`launch.executable` + `args` + `--xlqy-content=...`，工作目录为版本目录；启动器保留子进程句柄，可选择最小化到托盘或退出。
- 离线：取指针失败时直接启动 `current`，不因签名过期或网络故障阻止单机游玩。**启动器 build 3 起**（见 §4.9）：检查期间“开始游戏”即可点击；
  检查失败显示“网络较慢或无法连接下载服务器，这次没能检查更新。可以直接开始游戏，或点击“重试”。”，“检查更新”按钮变为“重试”。
  （build 1/2 的旧行为：每个请求整体 5 s／10 s 超时、无重试，见 §4.9 的问题记录。）
- 启动前自检（启动器构建 15 起，`look.rs`）：
  - 平常启动：逐个查程序文件（`content/` 以外）的大小，再查 `content/` 各文件夹自己的修改时间。文件夹里增、删、改名一个文件，它的时间就变。
  - 装好、更新、修复之后，上次没有正常结束，或者任何文件夹时间不对：查全部文件的大小和图片，带进度，可以点“取消”跳过，下次再查。
  - 全部查过才写 `state/folders.txt`。磁盘不更新文件夹时间的（如 exFAT）不写，每次都全查。
  - 限度：平常启动看不出 `content/` 里被原地截短的文件，要等下一次全查或“验证并修复”。
  - 机械硬盘冷启动实测（3.0.5，约 9.3 万个文件）：以前约 43 秒，现在平常约 1.7 秒，全查约 12 秒。
- “验证并修复”做全量 SHA-256（3 GB 在 M 系列多线程约数秒到十余秒，HDD 更慢）。
- 运行检测：游戏在 `versions/<n>/` 的 in-use 文件上持 OS 文件锁（macOS `O_EXLOCK`=flock，Windows 共享模式 0；见 §8 Phase 3；
  `desktop/electron/inuse.js`）。启动器经 `XLQY_INUSE_FILE` 传入 `.inuse` 的路径。
- 多开（同一台电脑同时运行多个游戏窗口；macOS arm64 与 Windows x64）：
  - 联网模式最多 8 个进程。每个进程启动时（app ready 之前）按 0..7 取第一个空闲槽位：对 `<userData>/instances/slot-<N>.lock`
    加独占、非阻塞的 OS 锁（与 in-use 相同的打开标志，进程退出或崩溃后由系统释放；`desktop/electron/instance.js`）。
    槽位 0 沿用原来的 userData（老玩家记住的帐号、设置、缓存不变；它还要拿到 Electron 的 `requestSingleInstanceLock()`，
    以免与多开之前的旧版本游戏共用同一 profile）；槽位 N>0 用 `<userData>/instances/<N>`（`app.setPath("userData")`），
    Chromium profile 锁、localStorage（记住的帐号、界面语言）互不冲突；日志在同一日志目录下按窗口编号命名
    （`xlqy.log`、`xlqy-2.log` … `xlqy-8.log`）。8 个槽位都被占用时弹出「最多同时运行 8 个游戏窗口」并退出。
    槽位 N>0 的窗口标题为「仙侣奇缘 (N+1)」。
  - 离线模式（自带服务器 + 一个 SQLite 存档 `<userData>/save`）仍只允许一个进程：另加 `<userData>/instances/offline.lock`，
    第二个离线进程弹出「离线模式只能运行一个游戏窗口」并退出（自动化测试设置了自己的 `XLQY_SAVE_DIR` 时不受此限）。
    离线进程同样占一个槽位（不与联网窗口共用 profile），存档位置不随槽位改变。
  - 远程资源磁盘缓存 `<userData>/asset-cache` 由所有窗口共用：写入先写本进程的临时文件（`.<pid>.tmp`）再原子 rename，
    内容按目录摘要／内容哈希寻址（两个进程写入的字节相同），没有需要改写的共享索引文件；启动清理和 LRU 裁剪容忍
    其他窗口同时删除文件（`remote_assets.js`）。
  - in-use：每个窗口持自己的 `versions/<n>/.inuse-<槽位>`，因此版本一直被标记为使用中，直到**最后一个**窗口退出。
    另外，`.inuse` 作为兼容标记：空闲时由某个窗口持有，其余窗口每 2 s 重试，持有者退出后几秒内被接管，
    所以多开之前的旧启动器（只检查 `.inuse`）也能看到游戏在运行（接管前最多约 2 s 的空档）。
    `.inuse-<槽位>` 的内容说明窗口是怎样结束的（正常退出为空），启动器据此决定下次是否检查全部图片包。
    启动器检查 `.inuse` 与 `.inuse-0` … `.inuse-7`（`running.rs`）；`launch --wait` 对 `.inuse` 只做非阻塞加锁，
    已被游戏窗口持有时不再等待。
  - 启动器据此：显示“游戏运行中”；游戏运行时“开始游戏”**仍可点击**，每点一次再开一个窗口（`launch` 不再因游戏运行而
    返回 `game-running`，窗口数量由游戏自己限制）；有新版本时运行中只开新窗口、不更新。
    **任一窗口运行时，安装／更新／修复／卸载／启动器自更新都拒绝执行**（`game-running`：“游戏正在运行。请先退出游戏再执行此操作。”），
    要求先关闭所有游戏窗口。（多开之前：允许在游戏运行时下载并准备新版本，下次启动生效；现已取消。）
    不删除被锁定的版本目录。

#### 窗口没有显示出来（启动器 0.5.10 之后的版本）

启动器的窗口就是一个网页。网页引擎起不来（显卡驱动出错、WebView2 损坏、被别的程序拦住）时，窗口一直是空的，
网页里写的任何提示都看不到。所以（`launcher/crates/xlqy-launcher/src/page_watch.rs`）：

- 窗口底色和网页一样是深色，网页还没来时不再是一片白。
- 网页发来第一个命令（`get_state`）就算起来了，日志里写 `ui: the page is there`。15 秒没有等到，弹出系统自己的提示框（只有 Windows；macOS 只写日志）：
  - 「是」：带上原来的参数和 `--plain-window` 重新打开，这次不用显卡画窗口。浏览器参数不同的窗口不能共用数据目录，所以它用自己的 `without-gpu` 目录。
  - 「否」：打开日志文件夹，窗口继续等。
  - 提示框开着的时候网页来了，就什么也不做。
- `--plain-window` 也没有起来，就写明可以试什么。这个方式不保存，下次启动仍然先用显卡。
- 看不出来的情况：网页在运行，只是画不出来。

有新版本、但游戏窗口还开着时，更新要等到所有窗口都关掉。以前界面只说「发现新版本」，按钮却是「开始游戏」，打开的还是旧版本，玩家不知道。
现在状态栏直接写明原因和做法（`app.rs` 的 `update_waits`）。

### 4.8 卸载

- 入口：启动器的“卸载”按钮；Windows“应用和功能”里的 HKCU 卸载项（运行 `"XLQY Launcher.exe" --uninstall`）；CLI `cli uninstall --yes [--delete-saves]`。
- 游戏运行中（任一窗口）或另一个启动器正在用游戏目录时拒绝（`game-running` / `busy`）。检查的是**实际的游戏目录**（设置里的位置，不只默认位置）。
- 先处理没做完的“移动游戏目录”（§4.10），再删除：快捷方式 → HKCU 卸载项 → 游戏目录 → 启动器根 → 用户日志 → 启动器本身（Windows 上自删由退出后的隐藏 `cmd` 完成）。
- 游戏目录在哪就删哪：默认位置、首装时选的位置、移动后的位置，以及中断的移动留下的两端。
  自选位置只删启动器建的内容（`versions/`、`staging/`、`state/`、`logs/`、`.xlqy-moving` 半成品），删完为空才删文件夹；玩家自己放进去的文件保留。
- **存档**：在 Electron `userData`（Windows `%APPDATA%\XLQY`，macOS `~/Library/Application Support/XLQY`），**不在游戏目录里**。
  卸载会问是否保留，默认保留：启动器里是“同时删除存档（无法恢复）”复选框（默认不勾，勾了再确认一次）；
  Windows 卸载项是第二个确认框“要保留存档吗？”（选“是”保留，“是”是默认按钮）；`--quiet` 和 CLI 不加 `--delete-saves` 时保留。
- macOS：启动器“卸载”删除游戏目录（含自选位置）、`XLQY Games/` 数据目录和 `~/Applications/XLQY Launcher.app`；直接把 `.app` 拖到废纸篓只删启动器，游戏目录要自己删或先在启动器里卸载。

### 4.9 慢网络（中国大陆玩家）与启动器 build 3（2026-11-20）

**问题记录**（玩家反馈：“正在检查更新，过一会就说离线；启动器自更新到 0.2.0 后还在用旧的游戏端”）：

- 大陆到 `dl.example.com`（Cloudflare）实测：可达但慢，640 B 指针 TTFB 250–1,340 ms、总耗时 1–5.7 s。
- 启动器 build 1/2 的窗口检查 `check_job`：`DefaultTransport::with_timeout(5)`（“检查更新”按钮 10 s），这是 ureq 的 **整次请求总超时**，且无重试；
  检查要依次取 `keys.xsg`（276 B）、渠道指针（640 B）和**游戏清单（0.7.0 为 4,971,096 B）**。清单在 5 s 内取完需要约 1 MB/s 以上，
  任何一步超时都是 `Kind::Network` → 已安装时显示“离线，未检查更新”，`available` 为空，“开始游戏”直接启动旧版本。
- 自更新只在一次检查成功后进行，且只需 1.4 KB 清单 + 1.9 MB blob（10 s 总超时），所以“自更新成功、游戏检查总失败”在慢网络上很自然：
  启动器 2 的版本检测本身没有错误，它读到的就是已安装的旧 build，只是检查一直失败。
- 复现（本 Mac，用户态限速代理 300 KB/s + 连接 0.8 s + 首字节 1.2 s）：线上已发布的启动器 2 `cli check` 在清单处 `read: timeout: global` 失败（10 s）；
  serve-lib 镜像 rel-0.6.2 → 启动器 1 装 build 8 → 切到 rel-0.7.0 → `cli self-update` 1→2 成功（13 s）→ 启动器 2 `cli check` 同样失败，`status` 仍为 8。

**build 3 的行为**：

- 传输：没有整次请求总超时；连接 20 s、首字节 60 s、**停滞** 45 s（`timeout_per_read`，有字节在动就不断开）、单个 body 上限 2 h。
- 窗口检查只取 `keys.xsg` + 指针（`ops::check_pointer`，< 2 KB），用 channel entry 的 `manifest_sha256` 判断是否有更新；清单只在安装时下载（有字节进度）。
  已安装版本的清单直接用本地 `state/manifests/<sha>.xsg`（同样校验签名与摘要），不再每次启动下载 5 MB。
- 重试：小文件按轮次遍历所有 base，4 轮，退避 2/4/8 s（±25%）；blob 仍为每镜像 8 次（1 s 起、上限 60 s）。重试计数进 `Progress::retries`，
  界面显示“网络较慢，正在重试（第 N 次）”。检查期间“开始游戏”可用；失败时文案见 §4.7，“检查更新”变为“重试”。
- 镜像：build 3 把最近一次验证通过的渠道指针 `base_urls`（签名内）记在 `state/mirrors.txt`，之后 `keys.xsg`/指针在配置的 base 失败时去这些镜像取。
  **清单与 blob 用同一顺序**：先配置的 base，再 `mirrors.txt` 记住的镜像，最后才是本次指针的 `base_urls`（build 1/2 及 build 3 早期代码是指针 `base_urls` 优先，
  配置的国内镜像对 4.9 MB 清单不生效；`tests/mirror_order.rs`）。所以加国内镜像只需发布新指针，无需重新打包启动器；镜像返回的一切仍按 root key、签名摘要与 seq 校验。
- 再次运行 Setup 保留已有设置中的安装位置与界面语言（之前会重置为默认位置，导致找不到已装游戏）。
- 本机测试：`tests/slow_network.rs`（进程内慢速/断流 HTTP 服务：5 s 以上的 body 不被截断、慢链路安装+快速检查、本地清单复用、断流重试、Range 续传、记住的镜像、自更新 1→2 后更新游戏）。

#### 4.9.1 火山云备用镜像与镜像分层（启动器 build 5，2026-11-20）

用户决定：“火山云，一兆就一兆，无所谓的…Back up用火山云这个”。镜像 `http://mirror.example.com/`（`docs/china-mirror.md`）与 `dl.example.com` 同布局、每次发布由镜像自己的脚本同步，但出方向只有约 1 Mbit/s 且所有玩家共用，所以只能是**真正的备用源**。

**问题**：build 3/4 的 `download.rs` 在一个镜像对某个 blob 用完 8 次尝试后，把它**降级到队尾，影响之后所有 blob**。如果备用源也在列表里，Cloudflare 一次抖动就会让剩下的整个安装都走 1 Mbit/s 的备用源。

**两层镜像**（`launcher-core/src/mirrors.rs`）：

- **主源（primary）**：配置的 base（默认 `https://dl.example.com/`）→ `mirrors.txt` 记住的 `base_url=` → 指针签名的 `base_urls`。
- **备用源（backup）**：内置备用 → `mirrors.txt` 记住的 `backup_url=` → 指针签名的新字段 `backup_base_urls`。同一 URL 同时出现在两层时算备用（配置的 base 除外，它总是主源）。
- **每个文件都先走主源**：blob、`keys.xsg`、渠道指针、清单都一样。只有这个文件在主源上失败（含原有的重试）后，才用备用源取它；不再有“降级影响后续所有 blob”。
- **冷却**：主源出现**主机级失败**（没有 HTTP 应答：DNS、TCP、TLS、超时、断流；或 HTTP 5xx/408/429）后冷却 **60 s**（`mirrors::COOLDOWN`，`DownloadOptions::mirror_cooldown`）：冷却期内其他 blob 跳过它、直接走下一层；冷却结束后**只放一个 blob 去探测**（half-open），成功则所有 worker 恢复用主源。
  60 s 的理由：一个 blob 在主源上用完 8 次重试要 2–5 分钟，冷却让其他 5 个 worker 不必各自再等一遍；同时一次抖动最多让约 1 分钟内开始的 blob 走慢的备用源。
  **文件级失败不触发冷却**：404 等 4xx、内容摘要不符只让这一个文件换源。冷却中被跳过的镜像在其他都失败后仍会最后再试一次，所以不会因为冷却而失败。
- **小文件**（`remote.rs` `fetch_first`）：仍是 4 轮（退避 2/4/8 s），前 `RetryPolicy::primary_rounds = 2` 轮只用主源，之后的轮次在主源后面加上备用源；主源全部在冷却时备用源立即加入（同一次检查里 `keys.xsg` 已经超时，取指针就不再先等主源）。
  所以“检查更新”时 Cloudflare TLS 超时，最终会从备用源拿到指针，而不是显示离线（`tests/mirror_tiers.rs`）。
- **信任不变**：备用源只是不可信的传输。根公钥 → `keys.xsg` → 指针 → 清单的签名、摘要、长度、seq 防重放与回滚检查完全不变；备用源给的坏 blob 会被拒绝。
- 日志：从备用源取的请求带 `(backup mirror)` / `trying backup mirror` 标记，冷却记 `mirror … cools down`，方便看玩家贴的日志。

**备用地址从哪里来**：

- **内置**：`mirrors::DEFAULT_BACKUP_BASE_URL = "http://mirror.example.com/"`，只在主源是默认 `dl.example.com` 时生效（`mirrors::builtin_backups`）。首次启动就需要它：取指针之前还不知道指针里的备用列表。
  配置了自定义 base（测试站点、私有镜像、e2e）时没有内置备用，测试不会连到真实镜像。
- **指针字段 `ChannelPointer.backup_base_urls`**（`schema/dist/dist.fbs` 末尾追加，vtable slot 16）：以后换镜像地址只需发布新指针。`xlqy-dist channel --backup-base-url U`（可重复；省略则沿用上一指针；`--clear-backup-base-urls` 清空；必须是 http(s) 且不能同时在 `--base-url` 里）。
  验证通过的指针的备用列表记在 `state/mirrors.txt` 的 `backup_url=` 行。
- **不写进 `settings.txt`**：设置文件对未知键是 fail-closed，旧启动器（或旧 Setup）读到新键会失败。

**旧启动器（build ≤ 4）的兼容与上线安全**：

- build 4 只读指针的 `base_urls`（slot 12）。新字段是追加的 FlatBuffers 字段，旧代码完全看不到；`backup_base_urls` 为空时编码与 build 4 **逐字节相同**（`dist-core` `channel_codec::old_launcher_compat`：冻结的 build-4 指针字节、按 build-4 的 slot 读取新指针）。
- build 4 读 `mirrors.txt` 只取 `base_url=` 行，`backup_url=` 行被忽略；它重写 `mirrors.txt` 时会丢掉 `backup_url=` 行，但内置备用仍在，下一次新启动器检查又会写回。
- **绝不能把镜像放进 `base_urls`**：build 3/4 会把它当普通镜像，并在 Cloudflare 一次失败后把 Cloudflare 降级，之后都卡在 1 Mbit/s 的镜像上（这正是上面的问题）。所以镜像只进 `backup_base_urls`，旧启动器永远不会用到它；新启动器即使不发布该字段也有内置备用。
  因此发布顺序没有限制：新指针可以在新启动器上线前或上线后发布。
- 实测（2026-11-20，本 Mac）：用 build 4 的源码（`9b23eddfd`，启动器 0.3.1）编译的 CLI，对新 `xlqy-dist` 写出的带 `backup_base_urls` 的签名指针：`install`、`check` 正常；主源不可达时直接报网络错误、**一次也没有请求**备用地址（备用地址是一个记录请求的本地服务）；`mirrors.txt` 只写了 `base_url=`。同一目录换成新启动器后写入 `backup_url=`，主源不可达时去请求了备用源。
- **镜像要及时同步**：备用源上的 `keys.xsg`／指针如果比玩家已经接受过的旧，仍按防回滚规则拒绝；因为来自备用源，启动器把它报告为网络问题（离线，已安装的游戏照常启动），不当作签名告警（`remote::stale_backup`；来自主源的回滚仍是签名失败）。但这时玩家拿不到更新，所以每次发布后尽快跑镜像的 `fetch-release.sh` / `publish-release.sh`（`docs/china-mirror.md` §2）。

测试：`launcher-core/tests/mirror_tiers.rs`（主源正常时备用源 0 请求；主源 404 一个 blob 时只有这个 blob 走备用源；主源全挂时从备用源装完；主源超时一次后冷却期内其他 blob 不再试主源；指针在主源超时时检查经备用源成功；备用源给的坏 blob 被拒绝且不进缓存；只在指针里签名的备用源被记住并在主源挂掉后使用，且 build-4 的 `base_url=` 读法看不到它；备用源上过期的指针被拒绝并报告为离线），`mirrors.rs` 单元测试（分层、404 不冷却、超时冷却、half-open 单探测）。

---


#### 4.9.2 下载源策略：何时改用备用源（启动器 build 8 候选，2026-11-25）

用户定的策略：**Cloudflare 始终是默认源**，火山云只在 Cloudflare 慢或不稳时当备用；按文件决定、下载过程中持续重新评估，不是一次性选择。`download::fetch_with_retry` 文档注释即规范，`tests/backup_fallback.rs` 固定行为。

- **规则 1：Cloudflare 慢**（任何地区）。`download::watch_primary_speed` 在有 worker 使用主源时（含重试等待）每 100 ms 采样主源的有效字节数；连续 `SlowPolicy::window`（12 s）平均低于 `min_bytes_per_s`（100 KB/s，备用源实测约 118–122 KB/s）就把**剩下的工作**切到备用源：正在主源上传输的文件立即停下（`mirrors::Moved`，不算主源失败），保留 `.part`，在备用源上用 Range 续传。之后每 `reprobe`（60 s）放一个文件去主源探测（`Use::SlowProbe`，一次尝试；探测持续一个窗口仍低于阈值也中止）；探测速度达标就整体切回主源。主源完全不通（握手挂起、拒绝连接）时有效速度为 0，也按此规则在一个窗口后切换。
- **规则 2：在中国大陆且 Cloudflare 不稳**（超时、断流、停滞、TLS 握手失败）。该文件在主源**第一次**网络失败后立即改用备用源，主源进入 60 s 冷却（§4.9.1），冷却期间其他文件直接走备用源，冷却结束后一个文件探测。小文件（`keys.xsg`、指针）同理：第一轮失败后下一轮就用备用源。
- **海外玩家**：Cloudflare 不稳但不慢时，照旧在 Cloudflare 上重试（每镜像 8 次、断流但有进展的尝试不计数，§4.9 / build 7），不使用冷却跳转；备用源只作为某个文件重试全部用完后的最后手段。除非 Cloudflare 对他确实慢，否则备用源不会排到前面。
- **多个备用节点同时用**（火山云镜像 + 东京 `/dist/`；内置列表 `XLQY_DEFAULT_BACKUP_BASE_URL` 用 `;` 分隔，指针 `backup_base_urls` 可列多个）：离开主源的文件由**有空槽、测得速度最快**的节点取走（`download::pick_backup`；未测过的节点优先，以便都被测到），所以快的节点分到更多；某节点对一个文件失败就冷却，文件交给下一个节点；速度不到最快节点 1/4 的节点只给 1 个槽。
- **每节点并发上限** `DownloadOptions::backup_concurrency = 2`：1 Mbit/s 的镜像一两个连接就跑满；其余 worker 等主源冷却/探测结束，而不是把更多文件压到慢源上。所以一次抖动最多让每个节点 2 个文件走备用源。
- **收回**（`Use::Reclaimable`，`SlowPolicy::reclaim_after = 20 s`）：因为主源被关（慢，或在中国冷却中）才到备用源的文件，在主源恢复可用后，如果剩余部分按当前速度还要 20 s 以上，就停下回到主源（`mirrors::Reclaimed`，不算失败）。实测（Windows 测试机，中国模式，Cloudflare 一次重置）：没有收回时 16 MB 的 blob 在镜像上多拖了约 1.5 分钟，Cloudflare 早已空闲。海外玩家因为主源整套重试失败才去备用源的文件不收回。
- **是否在中国**（`region.rs`，每次检查/更新在后台判断一次，不阻塞，最多等 15 s，未知按海外处理）：`XLQY_LAUNCHER_REGION=cn|abroad` 覆盖（测试、客服）；否则取主源自己的 `<主源>/cdn-cgi/trace` 的 `loc=`（Pages 域名上可用，已验证）；取不到时（联通玩家常见）系统时区（`Asia/Shanghai`、`China Standard Time` 等）或区域设置（`zh-CN`）是中国**且**备用源 3 s 内应答 `v1/keys.xsg` 才算在中国。不调用任何第三方 geo-IP，只访问我们自己的主机。
- **字节安全**：同一个 `.part` 可能前半来自 Cloudflare、后半来自备用源（Range 续传），但只有长度和签名清单里的 SHA-256 完全一致才会改名使用，不一致就删除重下。
- **日志**（查看日志）：`download source: region cn (cdn-cgi/trace loc=CN, … ms)`、`download source: backup mirror (primary too slow: … B/s over the last 12 s …)`、`download source: backup mirror for this file (in China and … unstable: …)`、`download source: primary again (probe … B/s)`、`backup mirror busy (2 files in flight): waiting`。
- 同一操作（检查、更新、自更新）的 keys/指针/清单/blob 共用一个 `mirrors::Health`（冷却、慢速状态、地区）：build 7 每一步各建一个，主源挂起时清单和每个 worker 都要重新等完自己的重试（测得一次全新安装向不通的主源发起 33 次握手）。

#### 4.9.3 按速度选下载地址（启动器 build 16 / 0.5.10，2026-12-29）

用户决定：“更新程序需要判断哪个 cdn 稳定然后动态选择”。哪个地址连得上而且快，就用哪个。4.9.2 的规则（先用主源、慢了再换备用、
按地区决定等多久）对桌面启动器不再起作用；手机端暂时还是旧规则（`DownloadOptions::choose = None`）。

**为什么改**：4.9.2 在主源连不上时，用第一个备用源来判断玩家在不在国内。第一个备用源也坏了，就会判断成“国外”，对着连不上的主源把重试全部做完。
在 0.5.8 的代码上实测（主源和第一个备用源都不应答，第二个正常）：判断成国内时一次检查更新 67 s，误判成国外时 221 s。新规则下是 4 s，完全不看地区。

**规则**（`choice.rs`、`download/chosen.rs`、`download/look_round.rs`）：

- **只用签名名单里的地址**：指针的 `base_urls` 和 `backup_base_urls`，按名单顺序。取 `keys.xsg` 和指针时名单还没拿到，用内置的和上次记住的。
  往名单里加一个地址只要发新指针，不用新启动器。
- **开始时**：同时向所有地址要一小块真实的数据（512 KiB，最多 4 s），取最快的；差不多快（1.5 倍以内）时取名单里靠前的，所以小机器放在名单最后。
  不等坏掉的地址。某个文件那里没有，就换一个文件再问，最多四个。
- **下载中**：
  - 断开两次、8 s 没有数据、内容摘要不对：换到其他地址里最快的，坏的那个 60 s 内不用。
  - 隔 5 到 100 s（随机，免得大家同时看）看一次别的地址，明显更快（名单靠后的要 2 倍，靠前的 1.2 倍）才换。
  - 换过去以后按全部传输的总速度算账，比原来还慢就回去，并且记住 5 分钟。去和回都带随机性：一条线很多玩家共用时，不会一起来、一起走。
  - 已经超过 3 MB/s，或者玩家设了限速，就不看。
- **没有放全的地址**（正在补文件的镜像）：缺哪个文件，马上问下一个地址，不等待，也不禁用；最近的文件里缺一半以上，才 60 s 内不用它，之后再看。
- **旧的指针**：主源 3 s 内答了就用主源的；否则比较所有答了的，取 `seq` 最大而且没有回滚的一份。镜像上还是旧指针时，既不会退回旧版本，也不会挡住更新。
- **不变**：每个文件都按签名清单里的 SHA-256 核对；下完的文件留着；所有地址都失败才暂停重试。
- 启动器更新自己、安装程序装启动器，用的是同一段代码。日志里每次选择都有一行 `download source: …`。

**名单里能不能放还没补全的镜像**：0.5.10 可以，0.5.8 不行。0.5.8 把 404 当成失败来重试，实测（60 个文件，主源很慢或连不上，另有一个完整的备用源）：
有 0% 或 30% 文件的镜像使下载时间变成 1.6–1.9 倍（151 → 274、283 s；219 → 354、405 s），但都能装完；有 90% 时没有明显影响；主源正常时完全没有影响。
更新只需要新的块，所以**新版本的块要先在镜像上放全，再换指针**（6.4 的顺序）。

测试：`tests/choice_of_host.rs`、`choice_filling_host.rs`、`choice_shared_host.rs`。

### 4.10 安装位置与移动游戏目录（2026-12-11）

**玩家反馈**：Windows 安装时不能改安装路径，不能在 C 盘和 D 盘之间选。

**原因**：设置里早有 `install_dir`，但 Setup 窗口一打开就自动安装到默认位置（`%LOCALAPPDATA%\XLQY\game`），安装位置那一栏在 Setup 模式被隐藏；
装好后启动器里的“安装位置”输入框只是改设置、不搬文件，改完游戏变成“尚未安装”，要重新下载 3 GB，旧目录留在原处。没有文件夹选择框，也没有任何检查。

**首装选位置**（`location.rs`，Setup 窗口与 `cli setup --install-dir DIR`）：

- Setup 窗口先显示默认位置和“更改…”（系统文件夹选择框，`tauri-plugin-dialog`），点“安装”才开始。
- 选中的文件夹里已有别的文件（或选的是磁盘根目录，如 `D:\`）时，游戏装到它下面的 `XLQY` 子文件夹，避免卸载时误删玩家的文件。
- 检查（不通过时给中文原因，“安装”按钮不可用）：必须是完整路径；不能是磁盘根目录、`C:\Windows`、启动器自己的文件夹；
  `Program Files` 只有可写时才允许；文件夹必须为空或不存在（已装好的游戏目录除外）；能真正建目录写文件（探测后不留痕迹）；
  剩余空间 ≥ 18 GB（下载或文件 + 游戏目录 + 安装时生成的高清图片；教程和网站也写 18 GB）；接着装没装完的不看这个数。中文路径没有问题。安装本身仍按清单精确检查空间（§4.4）。
- 位置写进 `settings.txt` 的 `install_dir`。更新、修复、XSF 转换、启动、卸载都从设置取（`ops::Config::from_settings`），没有地方写死默认路径；
  Electron 游戏的内容目录由启动器传入（`--xlqy-content`），存档与游戏日志在 `userData` / `%LOCALAPPDATA%\XLQY\logs`，与游戏目录无关。
- 已经装过（设置里的目录已有游戏）再运行 Setup 时，位置保持不变、不能改，提示去启动器用“移动游戏目录”。

**移动游戏目录**（`relocate.rs`，启动器“移动游戏目录…”，`cli move --to DIR`）：

- 游戏运行中、另一个启动器或安装/更新正在进行时拒绝。目标必须为空或不存在，不能在当前目录里面，且通过上面的同样检查。
- 同一个盘：一次目录改名。不同的盘：复制到 `<目标>.xlqy-moving` → 校验（当前版本全量 SHA-256，上一版本大小）→ 改名为目标 → 改设置（原子写）→ 删除旧目录。
- 日志 `launcher/move.journal`（`planned` → `copied` → `switched`）。每次启动、每个 CLI 命令、卸载前都会先处理没做完的移动：
  `planned` 时旧目录仍在用，删掉半成品（复制已校验并改名到位时则继续完成）；`copied` / `switched` 时新目录已完整，完成切换并删旧目录。
  旧目录只在设置已指向校验过的新目录之后才删，所以任何时刻崩溃都至少有一份完整的游戏，且不会只剩半删的旧目录。
- 显示进度（阶段“正在移动游戏文件”），可以取消；取消会删掉半成品，游戏留在原位置。
- 快捷方式和 HKCU 卸载项记录的是启动器的位置，不是游戏目录，所以不用改。存档不在游戏目录里，不随移动，也不会丢。

**测试**：`location.rs` / `relocate.rs` 单元测试（中文路径、磁盘不够〔模拟剩余空间〕、系统目录、Program Files、根目录、
同盘改名/跨盘复制的选择、每一步之后模拟崩溃再恢复、取消、游戏运行中、目标非空）；
`tests/install_location.rs` 集成测试（Setup 装到自选目录后更新/修复/XSF/启动都用它；移动中途取消后完整移动再校验与启动；同盘改名；
复制中途和切换后被杀再恢复；卸载自选目录并保留/删除存档；卸载保留玩家自己的文件；中断的移动后卸载；游戏运行时拒绝移动和卸载）。
界面自测 `--selftest` 检查 Setup 面板、“移动游戏目录…”/“卸载”按钮、真实的位置检查命令和“默认保留存档”的卸载确认框。

## 5. 更新

### 5.1 启动器自更新

启动器是渠道指针中的 `Product::Launcher`，走同一清单／blob 系统（通常 1–2 个 blob）。启动时检查；有新版本则后台下载、校验签名与哈希，然后在“下次启动”或用户点击“立即重启”时切换。
清单中的 `min_launcher_build_seq` 保证旧启动器不会尝试安装它不理解的游戏清单：此时先强制自更新。

| 平台 | 替换机制 |
| --- | --- |
| macOS | 新 bundle 写到 `~/Applications/.XLQY.app.new`；退出前调用 `renamex_np(new, current, RENAME_SWAP)`（APFS 原子交换目录），再删除旧的；运行中的进程持有旧 inode 不受影响。若启动器在 `/Applications` 且不可写，提示一次授权或改为用户目录 |
| Windows | 运行中的 exe 不能覆盖但可改名：`XLQY Launcher.exe` → `XLQY Launcher.old.exe`，新文件移入原名，启动新进程 `--post-update`，旧进程退出，新进程删除 `.old`。启动器拆成少量文件（exe + `resources/`），整体放在版本子目录 `app-<seq>\`，由一个极少变动的 `XLQY.exe` shim 选择最新版本，与 Chrome/Squirrel 做法类似；首版可只用改名方案 |
| Linux | AppImage 单文件：写新文件后 `rename` 覆盖（原子，运行中进程保留旧 inode）；`.tar.gz` 目录版用 `renameat2(RENAME_EXCHANGE)` 交换目录 |

**Phase 3 已实现** macOS 与 Windows 两行（Linux 不做）；实现细节与实测见 §8 Phase 3。

若平台签名可用：mac 新 bundle 必须同 Team ID、`codesign --verify --strict` 通过；Windows 校验 Authenticode 主体一致。这是附加检查，主信任仍是 Ed25519。

### 5.2 游戏更新

- 检查时机：启动器启动时、每 6 小时（启动器常驻时）、用户点击。
- 可选更新：显示更新说明与大小，“现在更新／稍后”；稍后仍可启动当前版本。
- 强制更新：`build_seq < mandatory_min_build_seq` 时，“开始游戏”变为“更新并开始”。**仅对联网玩法强制**；本机单机模式可选“离线继续玩旧版本”（见 §5.3）。
- 灰度：`rollout_permille` 与本机随机安装 ID 的哈希比较；不上传任何标识。
- 渠道切换：beta→stable 若 stable 的 `build_seq` 更低，视为降级，需先备份并提示存档兼容风险。

### 5.3 版本与“服务端最低版本”

桌面版的权威服务端是**随包附带的本机子进程**，客户端与服务端总是同一构建，因此不存在“游戏服务器拒绝旧客户端”的问题，也不需要服务端去强制最低版本。需要处理的是：

1. **存档兼容**：存档在 `userData/save/save.sqlite3`，独立于版本目录。清单携带 `save_schema_version`；更新前若该值上升，启动器把 `save.sqlite3` 复制为 `save.backup-<old_build_seq>.sqlite3`（保留最近 3 份）。回滚到旧版本时自动恢复对应备份，并提示“回滚后丢失新版本中的进度”。新版本首次打开旧存档时由服务端执行迁移（服务端职责，已有版本化存储规则）。
2. **未来联网玩法**（专用服务器、Steam 房间、或连到 `game.example.com`）：用清单中的 `protocol_tag`（与 Steam build tag 同一算法：协议 `.fbs` 字节 + 暂存内容哈希）在握手时比对；不一致时由服务端拒绝并让启动器提示更新。渠道指针的 `mandatory_min_build_seq` 只是让启动器提前提示。

---

## 6. 发布流水线

### 6.1 构建矩阵

| 产物 | 构建机 | 命令要点 |
| --- | --- | --- |
| WASM 客户端（共享） | Mac | `(cd client && trunk build --release --dist dist-desktop)` |
| `data/`、`assets/`（共享） | Mac（LFS 完整物化） | 运行 `tools/check-web-release-regressions.sh <assets>`（含 `runtime_json_ratchet`）作为发布门禁 |
| 服务端 macOS arm64/x64 | Mac | `sh godot/packaging/build_release.sh <dir>` 的服务端部分（`--remap-path-prefix`；注意 memory 中记录的 flatc target-dir 死锁，先预构建 flatc-rs） |
| 服务端 Windows x64 | `win-test-host` | 原生 `cargo build --release -p xlqy3-server --bin server` |
| 服务端 Linux x64 | `linux-build-host` | 同上 |
| Electron 游戏壳 ×4 | Mac（mac 两种 arch）；Windows/Linux 在对应主机 | `node package.js --app-only --server ... --client ... --out ...`（输出 `app/` + `content/`，§4.6） |
| 启动器 ×4 | 同上 | `pnpm tauri build`（Rust release，`CARGO_INCREMENTAL=0`） |

所有构建以同一 `source_commit` 为输入；各主机产物通过 SSH 拉回发布机，记录每个文件 SHA-256。

### 6.2 发布工具 `xlqy-dist`（Rust，复用 `xlqy-dist-core`）

```
xlqy-dist stage     --platform macos-arm64 --app <app tree> --content <dir> --out staged/<platform>
xlqy-dist build     --product game --version 0.3.1 --build-seq 42 --staged staged/ --store ~/xlqy-dist-store
                    # 计算 Entry，复用 store 中已有段，打新 blob，写未签名清单
xlqy-dist sign      --store ... --key ~/.config/xlqy-release/release-ed25519.key  manifests/<pending>
xlqy-dist channel   --store ... --channel beta --set game/*=42 --set launcher/*=7   # 生成新指针（seq+1），不发布
xlqy-dist assemble  --store ... --retain policy.toml --out site/                    # 硬链接组装 Pages 目录 + _headers
xlqy-dist verify    --site site/                                                    # 本地：每个 blob 解压与哈希、每个清单可安装、无 .json、文件数 < 19,000、单文件 < 20 MiB
xlqy-dist verify    --base-url https://dl.example.com --new-only                     # 远端：逐个下载新 blob 校验、检查 Content-Type/Content-Encoding/Cache-Control
xlqy-dist gc-report --store ...                                                     # 额度与压实建议
```

- 选 Rust 而非 Python：清单编码、CDC、zstd 参数必须与启动器**逐字节一致**，共享 crate 最可靠；Python（`uv run --with`）只用于胶水脚本（如多主机收集产物）。
- 可复用现有 `xlqy-pages-deploy` 的：分组策略（gameplay 局部性）、20 MiB 门禁、注册表校验、`verify` 的“重新读回逐项校验”思路、Wrangler Direct Upload 流程与 `_headers` 模式。`.xlqypack` 格式本身面向浏览器 Service Worker 的逐条目访问，与安装器的“整 blob 流式解压”需求不同，不直接复用，但 schema 风格保持一致。

### 6.3 dist store（发布机本地，仓库外）

```
~/xlqy-dist-store/
  blobs/<aa>/<sha>.xblob
  manifests/<sha>.xsg
  channels/{stable,beta}.xsg (+ history/)
  keys.xsg
  index.sqlite            blob ↔ 段 ↔ 版本 引用关系，供增量打包与 GC
```

store 是增量打包的事实来源，需备份（丢失时可从 CDN 当前部署全部下载恢复，因为全部内容寻址且已签名）。

### 6.4 部署：两段式、幂等

部署凭据只从 `~/.config/xlqy-cloudflare/` 读取并经环境变量传给 Wrangler，不打印、不写日志；Mac 上需
`NODE_OPTIONS=--dns-result-order=ipv4first`（token 的来源 IP 过滤拒绝 IPv6，错误 9109），或在独立部署主机上执行并通过 SSH 标准输入传 token。

1. **部署 A（内容）**：site = 保留集 blob + 新清单 + **旧**渠道指针。
   `pnpm dlx wrangler@4 pages deploy site --project-name xlqy-dist --branch main --commit-dirty=true`
2. **校验**：`xlqy-dist verify --base-url https://dl.example.com --new-only`；在三台测试主机上用真实启动器从**预发渠道**安装（启动器开发构建可指定 `--channel-url`，由于签名保证完整性，此覆盖安全）：首装、从上一版本增量、修复、离线启动，然后运行 `test_package.sh` 等价 E2E（登录、进地图、保存退出）。
   预发渠道建议：独立的 `channels/staging.xsg`，只有测试启动器订阅。
3. **部署 B（翻转）**：只替换 `channels/beta.xsg`（或 `stable.xsg`）的同一 site 再部署一次。因内容寻址，Wrangler 只需上传一个小文件。
4. 线上复核：取指针（带随机查询参数），校验 `seq` 与 `build_seq`。

幂等：重复执行任何一步结果相同（同输入同 blob、同清单哈希；指针 `seq` 只在 `channel` 命令中递增，重复部署同一 site 无副作用）。
任何一步失败都停在“新内容已上线、指针未变”的安全状态。

提升：beta 稳定 N 天后，`xlqy-dist channel --channel stable --set game/*=42` → 部署 B。

#### 6.4.1 实现（2026-11-15）：`dist/deploy/`

凭据实际来源（Q4）：部署在 **build-host** 执行，脚本在进程内读取 `~/.config/xlqy-ops/secrets-registry.md` 的 `CLOUDFLARE_API_TOKEN` 行（token + account id），
只经 HTTP 头与 Wrangler 子进程环境变量传递，所有输出替换为 `<redacted>`；上文 `~/.config/xlqy-cloudflare/` 路径保留为 `XLQY_CF_TOKEN_FILE`/`XLQY_CF_ACCOUNT_FILE` 备选。

```sh
# 发布机（Mac），在 build → sign → channel → assemble 之后：
dist/deploy/deploy-pages.sh --site <site> --root-pub <root.pub> [--run-id <name>]
#  1. stage：content/ = site 但渠道指针换成线上当前字节（经 build-host 取，带 ?n=random；404 = 尚无）；flip/ = site；
#     两棵树都过 `xlqy-dist verify --site`（证明旧指针引用的清单/blob 仍在）。硬链接，传输只算一份。
#  2. tar --no-xattrs -cf - | ssh deploy@build-host tar -xf -   → ~/xlqy-dist-deploy/runs/<run-id>/
#  3. build-host: python3 xlqy_pages_deploy.py deploy --dir ~/xlqy-dist-deploy/runs/<run-id>
#     token 校验 → 项目（缺失时 --create-project 创建）→ 域名附加 + CNAME（已存在且指向别处则中止）
#     → 复核线上指针未变 → 部署 A：pnpm dlx wrangler@4.155.0 pages deploy content --project-name xlqy-dist --branch main --commit-dirty=true
#     → 远端逐文件校验（Accept-Encoding: br, gzip；大小 + SHA-256 + Content-Type + 无 Content-Encoding）+ 服务行为探测
#     → 部署 B：wrangler pages deploy flip（只有指针不同）→ 校验线上指针与 keys.xsg 逐字节一致
```

`xlqy-dist verify --base-url`（Rust）未实现；远端校验由脚本完成：站点 blob 集合已由 `verify --site` 证明等于清单引用集合，
因此“每个站点文件逐字节一致”即“每个清单引用的 blob 可取且大小/哈希正确”。

实测（小测试站点，一次性密钥，渠道 `test`）：

| 步骤 | Wrangler 报告 | 预测新字节 | build-host 网卡 tx | 用时 |
| --- | --- | --- | --- | --- |
| v1 部署 A（首次，渠道不存在） | `Uploaded 5 files` | 21,026,989 | 32,652,092 B | 23.7 s（含 `pnpm dlx` 首装） |
| v1 部署 B（翻转 `test` → seq 1） | `Uploaded 1 files (5 already uploaded)` | 400 | 161,529 B | 10.5 s |
| v2 部署 A（改 1 个小文件：新 blob 18 B + 新清单 1,792 B，旧指针） | `Uploaded 2 files (6 already uploaded)` | 1,810 | 138,557 B | 8.2 s |
| v2 部署 B（`test` → seq 2） | `Uploaded 1 files (7 already uploaded)` | 400 | 93,698 B | 7.5 s |
| v2 重跑（线上已是 flip/） | 不部署，只全量远端校验 | 0 | — | < 2 s |
| v2 重跑 `--force-upload` | `Uploaded 0 files (8 already uploaded)` | 0 | 121,147 B | 8.2 s |
| 重跑旧的 v1 run（线上已是 seq 2） | 拒绝：`live v1/channels/test.xsg changed since stage` | — | — | — |

结论：Wrangler 按内容哈希跳过已上传文件，每次部署的固定开销约 0.1 MB（API + `_headers` + 清单），上传量 ≈ 新文件字节；
远端校验每次 0 失败；部署 B 后线上指针立即（首次请求即）是新字节，未观察到旧指针缓存。

全量游戏就绪度：脚本可直接用于 ≈ 3.3 GB 站点（文件数、单文件大小由 `assemble`/`verify --site` 门禁保证）；尚未执行。
预计耗时主要在 Mac → build-host 传输（DERP ≈ 2 MB/s 时约 30 分钟，tar 流不可续传）与首次上传；远端全量校验需从 Cloudflare 下载约 3.3 GB（增量发布用 `--new-only`）。

### 6.5 回滚

- **游戏回滚（首选）**：签发 `seq` 更高的指针，`build_seq` 指回旧版本（旧清单与 blob 在保留集中）。客户端视为“降级更新”，按 §5.2/§5.3 处理存档。
- **Pages 部署回滚（仅紧急）**：Pages 控制台/API 回到上一部署会把指针恢复成**更低 `seq`**，客户端会拒绝（防回放），因此只适合修复站点级事故（如误删 blob），随后必须再签发更高 `seq` 的指针。
- 启动器回滚：同游戏，`Product::Launcher` 指回旧 `build_seq`；启动器拒绝 `build_seq` 降级，除非指针显式标记 `allow_downgrade`（可在 schema 中增加，默认 false）。

### 6.6 秘密管理

- 仓库中不出现：Cloudflare token/account id、release 私钥、root 私钥、证书私钥、Apple 应用专用密码。
- 若以后搬到 GitHub Actions（参照现有 `operator95/xlqy-pages-deploy` 的 `release.yml`），Cloudflare token 存为 Actions secret；**release 私钥不进 CI**，签名在发布机本地完成，CI 只做构建与上传已签名 site。
- 仓库内 `.gitignore` 增加 `site/`、`staged/`、`*.key`；pre-commit 检查拒绝 Ed25519 私钥 PEM/原始 32 字节 key 文件。

---

## 7. 安全与故障模式

| 威胁／故障 | 防护 |
| --- | --- |
| MITM / 恶意代理 | TLS（系统信任库）；且所有指针、清单、密钥集必须通过 Ed25519 签名链，blob 必须匹配清单中的 SHA-256。TLS 被企业代理替换证书也无法注入内容 |
| CDN 投毒／Cloudflare 账户或 token 泄露 | 攻击者能替换文件但无 release 私钥，无法签名 → 客户端拒绝。最坏情况是拒绝服务（删除文件） |
| 回放旧指针／降级攻击 | 指针 `seq` 单调；`keys.version` 单调；`build_seq` 不降级（除非显式授权） |
| 冻结攻击（一直给旧指针） | `expires_unix` 软过期：过期后提示“无法确认最新版本”，但不阻止单机 |
| release key 泄露 | root 签新 `keys.xsg` 吊销；root 离线保存，两把互为备份 |
| 部分部署／缓存不一致 | 内容先上线、指针最后翻转；保留集保证新旧指针引用的内容在新部署中都存在；Pages 部署本身原子切换 |
| 边缘缓存旧指针 | 随机查询参数绕过；`seq` 检查；最多只是晚一些看到更新 |
| 下载损坏 | 存储哈希 + 解压长度上限 + 解压哈希 + 文件哈希四重校验；坏 blob 删除重下，换镜像 |
| 自动压缩／Content-Encoding 变化 | 哈希针对 HTTP 解码后的字节；发布校验实测 `_headers` 生效 |
| 压缩炸弹／路径穿越／符号链接逃逸 | 解压限长；发布端与客户端双重校验路径；符号链接目标规范化后必须在树内；绝不跟随安装目录外的已有符号链接写文件 |
| 磁盘满 | 开始前估算；写入中 `ENOSPC` → 暂停、保留已下载 blob、提示释放空间；从不在提交点前修改 `current` |
| 权限不足 | 默认用户目录安装；自定义目录先做写入探测；Windows 不要求管理员；不写 `Program Files` |
| 杀毒软件拦截／隔离 | 启动器在写出后再次 `stat` + 哈希；若文件消失或被锁，提示把安装目录加入排除列表并给出“修复”；Setup 尽量签名并提交误报；不做进程注入等可疑行为 |
| 游戏运行中更新 | 新版本写新目录，只翻转指针；锁定中的版本不删除 |
| 断电／崩溃 | journal + 单一原子提交点；启动时恢复 |
| 时钟错误 | `expires_unix` 只做提示，不用于拒绝；`seq` 不依赖时间 |
| 隐私 | 启动器只做匿名 GET，不发送账号、设备 ID 或遥测；灰度用本机随机数 |
| Cloudflare 条款执行风险 | 多镜像 `base_urls`；R2/GitHub Releases 后备（§2.2） |

---

## 8. 分阶段实施计划

### Phase 0：验证与原型（1–2 天）

- [x] 新建 Pages 项目 `xlqy-dist` + 自定义域 `dl.example.com`（Q4 已批准；2026-11-15 由 `dist/deploy/xlqy_pages_deploy.py deploy --create-project` 创建，
  DNS `dl.example.com CNAME xlqy-dist.pages.dev` proxied，域状态 `active`）。token 具备 Pages 编辑与 DNS 编辑权限，无权限错误。
- [x] 上传测试 blob（15.2 MiB / 5.6 MiB / 22 B，由 `xlqy-dist` 用一次性密钥构建）与 `.xsg`，实测：`Content-Type`、是否被 gzip/Brotli、Range 返回 200、`ETag`/`304`、
  随机查询参数、二次部署时 Wrangler 实际上传量。结果见 §2.4、§6.4；runbook 见 [`dist-deploy-runbook.md`](dist-deploy-runbook.md)。测试渠道 `test` 已发布。
- [ ] 全量游戏站点（≈ 3.3 GB）首次部署：脚本已就绪，未执行（需正式 root/release key 与传输窗口，见 runbook §6）。
- [x] Tauri 2 hello-world（含中文 UI）构建并实测（2026-11-16，`launcher/`）：macOS arm64 `.dmg` 1.38 MiB、Windows x64 NSIS 1.08 MiB／MSI 1.53 MiB；
  两平台系统字体 CJK 渲染自检通过；Windows 无 WebView2 时的表现已记录（NSIS 在线引导；裸 exe 弹 “Error” 框不退出）。见 §4.1。
  Linux AppImage／`.deb` 不再需要（Q6：不支持 Linux），未测。
- 验收：实测数字写回本文 §2、§4.1。

### Phase 1：内容模型与发布工具（核心）

- [x] `schema/dist/dist.fbs` 与生成代码；签名信封与域分离；单元测试（AAA）：篡改任一字节即失败、错误 payload_type 拒绝、`seq` 回退拒绝。
- [x] `xlqy-dist-core`：Entry 计算（NFC、路径校验、符号链接）、FastCDC、确定性 blob 打包、增量复用、清单编码。
- [x] `xlqy-dist build/sign/channel/assemble/verify`（另有 `keygen`、`keyset`）。
- [x] `package.js`/`main.js` 内容外置（§4.6），`test_package.sh` 原两阶段与新增外部内容阶段均通过（2026-11-15，macOS arm64）。
- 验收：对当前工作树构建两次 → blob 集合与清单哈希完全一致；`verify --site` 通过；站点文件数、最大文件、无 `.json` 门禁通过；用 `HEAD` 与当前工作树分别构建两个版本，增量 blob 字节约等于实测的 842 MiB 差异的 zstd 大小。

#### Phase 1 实现说明（2026-11-15）

- 构建：`cd dist && CARGO_INCREMENTAL=0 cargo build --release`；测试：`cargo test --release`（40 个：35 单元 + 5 端到端，全部通过；`cargo clippy --all-targets` 无警告）。
  生成代码由 `build_support/flatc.rs` 新增的 `generate_schema()` 完成（`generate_wrapper()` 行为不变）；使用默认 target 目录，避免 flatc 嵌套构建死锁。
- 签名：`Signed` 外层必须与规范重编码逐字节一致，所以篡改**任意**字节（包括 FlatBuffers 校验器会忽略的填充字节）都被拒绝；签名消息带域分离前缀；
  渠道 `seq` 回退、同 `seq` 不同内容（equivocation）、keyset `version` 回退均拒绝（`trust.rs`，供启动器使用）；`channel` 命令拒绝 `build_seq` 降级（需 `--allow-downgrade`）。
- 密钥：`keygen` 生成 `<key>`（0600）+ `<key>.pub`；加载私钥要求文件 0600、目录 0700、不在任何 git 工作树内；默认路径 `~/.config/xlqy-release/release-ed25519.key`。key id = SHA-256(公钥) 前 8 字节。测试只用内存或临时目录中的一次性密钥。
- 打包：> 8 MiB 文件 FastCDC（512 KiB / 2 MiB / 8 MiB）；按（压缩类别、目录前 4 段分组、路径、偏移）排序后填充到解压 16 MiB，组边界处半满即断开；PNG/JPG 等已压缩格式 zstd-3，其余 zstd-19；
  blob 存储 ≤ 20 MiB 强制；同内容去重；打包参数写入清单 `pack_params`。分组函数 `pack::group_key` 可替换为 `xlqy-pages-deploy` 的玩法局部性分组。
- 增量：`build --previous <manifest>` 按内容哈希索引旧清单的整文件段，分段文件解压旧 blob 计算段哈希；命中即引用旧 blob。
- Q2：content 中 JSON 默认允许（不透明 blob 字节）；`build --forbid-ext json` 可一键改为禁止。站点门禁：只允许白名单路径、任何路径含 `.json` 即失败、单文件 ≤ 25 MiB、文件数 ≤ 19,000、`_headers` 必须含规则且不得出现 `json`。
- `verify --site` 本地校验：门禁 → root 公钥验 `keys.xsg` → release key 验每个渠道指针与清单（文件名 = 摘要）→ 每个 blob 存储/解压长度与哈希 → 每个文件条目哈希；不允许未引用 blob。远端 `verify --base-url` 未实现（不部署）。

#### Phase 1 实测（macOS arm64，本 Mac，10 核，2026-11-15）

输入模拟 §4.6 的目标布局（未改 `package.js`）：`app/Electron.app`（Electron 45.1.0 原始 bundle，含框架符号链接）、`app/resources/app/{main.js,package.json}`、
`app/resources/bin/server`、`app/resources/client`（`client/dist-desktop`）、`content/data`、`content/assets`。

| 测量 | 结果 |
| --- | --- |
| 当前工作树全量构建 | 35,047 条目（34,299 文件，18 个分段大文件），安装 3,437,359,158 B；去重后解压 2,938,211,241 B；**193 个 blob，存储 2,483,895,493 B（≈ 2.31 GiB）**；用时 52–76 s，峰值 RSS 1.6 GB |
| 两次独立构建（不同 store） | blob 集合逐文件 SHA-256 完全一致；未签名清单 SHA-256 均为 `b9470235…ac1a8a`（5,233,768 B）；同一 release key 签名后清单均为 `508ea7ab…35002a` |
| v1 = `git archive HEAD`（`ee598c89e`）的 `assets/`+`data/` + 同一 app 部分 | 28,414 条目，安装 2,817,071,093 B；153 个 blob，存储 1,840,524,223 B |
| v2 = 当前工作树，`--previous` v1 | 复用 19,972 / 34,436 个 piece、141 个旧 blob；**新增 99 个 blob，新 blob 存储 1,423,318,556 B（≈ 1.33 GiB），解压 1,494,137,949 B**；用时 16 s |
| 增量核对 | 独立脚本统计当前工作树中内容不在 HEAD 的唯一文件：13,719 个、1,494,137,949 B —— 与新 blob 解压字节**完全相等**（app 部分 100% 复用）。比 §3.2 的 842 MiB 大，因为当前工作树另有 6,441 个未跟踪新文件 |
| 全新安装 v2 需要下载 | 240 个 blob、3,099,690,412 B；对比全量重打 2,483,895,493 B，全新安装效率 ≈ 80%（< 85% 压实阈值，说明一次大更新后即应考虑压实，见 §3.7） |
| `assemble`（store 硬链接，2 清单 + 2 渠道 + keys） | 258 个文件、3,273,323,618 B，最大文件为 16,767,770 B 的 blob；无 `.json`；0.5 s |
| `verify --site` | 通过，17 s（36 CPU·s），峰值 RSS 1.0 GB：252 blob 解压 3,781,162,083 B、62,157 个文件条目全部校验 |
| 负向实测 | 翻转 blob 一个字节 → `stored sha256 mismatch`；翻转清单一个字节 → 摘要不符；站点放入 `setup.json` → `site contains a JSON path`；用错误 root 公钥 → `0 valid trusted signature(s)`；`beta` 从 2 降到 1 → 拒绝 |

下一步：§4.6 `package.js`/`main.js` 内容外置（`--xlqy-content` / `XLQY_CONTENT_DIR`）；Windows x64 在 `win-test-host` 上构建同一清单（无执行位，`mode` 统一 0644，必要时加 `--exec` 规则）；
压实（compaction）与 `gc-report`；~~远端校验、`build-host` 上的部署脚本~~（2026-11-15 完成，见 §6.4.1，`dist/deploy/`）；Phase 2 启动器在 `dist/` 中复用 `xlqy-dist-core`。

### Phase 2：启动器 MVP（macOS arm64 先行）

- [x] 下载器（并发、重试、续传、镜像回退）、安装事务（staging、硬链接/clonefile、journal、原子提交）、离线启动、运行检测。
- [x] UI：安装、进度、开始游戏、检查更新、验证并修复（中文；Windows 建窗前 WebView2 自查）。
- 验收（脚本化 E2E，不操作用户桌面）：
  1. 本地 `serve-lib` 提供 site 目录（Tailscale 地址）→ 首装 → 启动游戏 → 复用 `test_package.sh` 的登录/进地图/保存退出断言；
  2. 下载中途 kill → 重启续传，已完成 blob 不重下；
  3. 篡改一个 blob → 安装失败且 `current` 不变；
  4. 发布 v2 → 增量下载字节 ≤ 新 blob 总和；
  5. 安装中断电模拟（kill 于提交点前后）→ 恢复后均为一致版本；
  6. 断网 → 启动已安装版本。

#### Phase 2 实现说明（2026-11-15）

- 代码：`launcher/crates/xlqy-launcher-core`（无 UI 的核心库 + 无界面前端 `xlqy-launcher-cli`）与 `launcher/crates/xlqy-launcher`（Tauri 2 UI，
  另有 `xlqy-launcher cli <命令>` 走同一代码路径）。内容模型全部复用 `dist/crates/xlqy-dist-core`（信封验签、`TrustState` 防回放、
  `decode_blob` 限长解压、清单校验）；dist 侧唯一改动是 `schema/dist/dist.fbs` 追加本地状态表 `InstalledVersion`/`TrustedChannel`/`InstallState`（只追加字段，CDN 不提供）。
- 根公钥是构建输入：`XLQY_LAUNCHER_ROOT_KEYS=<a.pub;b.pub|hex>`（`xlqy-dist keygen` 的 `.pub`），`XLQY_LAUNCHER_ROOT_THRESHOLD`、`XLQY_LAUNCHER_BUILD_SEQ`；
  未设置时启动器对所有检查失败关闭（Config 错误）。测试一律用一次性密钥。
- 下载：`ureq` 3 + rustls + `rustls-platform-verifier`（HTTP/1.1，6 个并发连接；未用 HTTP/2）；渠道指针/密钥集带随机查询参数；清单按 `entry.manifest_length` 限长并比对摘要；
  blob 流式写 `staging/blobs/<sha>.part` 边下边哈希，长度与 SHA-256 正确才改名为 `.xblob`；每镜像指数退避重试（默认 8 次，1 s 起、上限 60 s、±25% 抖动），
  校验失败只在同镜像重试一次就换镜像；耗尽的镜像降级到列表末尾；镜像顺序 = 指针 `base_urls` + 配置的 base URL；可选全局限速；可取消。
  续传以 blob 为粒度：重启后重新哈希已完成的 `.xblob` 并保留，丢弃 `.part`（不依赖 Range）。
- 增量规划：按内容哈希复用任一已安装版本（current/previous）中的文件；**分段大文件中与旧文件相同的段（同 blob/偏移/长度，FastCDC 保持稳定）直接从本机旧文件拷贝**，
  只下载变化段所在的 blob（首轮 E2E 发现：只按文件复用时，`task_ir.json` 末尾加一个换行会多下 3 个旧 blob、2.4 MB）。
- 安装事务：`journal begin` → staging（APFS `clonefile`，否则同权限时硬链接，否则复制）→ 写段 → **全量 SHA-256 校验**（复用来的文件若损坏则改为从 blob 重下）
  → 设只读/可执行位 → `rename(staging/<n>, versions/<n>)` → 原子持久写 `state/installed.xst`（magic + SHA-256 + FlatBuffers；**唯一提交点**）→ 删 journal → 清理
  （保留 current+previous 与运行中的版本，删 blob 缓存与无引用清单）。失败时立即回滚未提交事务（已完成 blob 保留）；启动时 `recover` 幂等处理崩溃残留。
  `XLQY_LAUNCHER_FAULT=<点>[:n]`（`after-journal`/`blob-done`/`before-rename`/`after-rename`/`after-commit`）供 E2E 在指定点以退出码 86 中断。
- 运行检测：`versions/<n>/.inuse` 上的 OS 锁（`File::try_lock`，flock/LockFileEx；`launch --wait` 时启动器代持）或 `state/running` 中仍存活的 pid；
  运行中允许下载并提交新版本（下次启动生效），不删除运行中的版本，拒绝修复与二次启动。一个安装目录同时只允许一个启动器（`state/launcher.lock`）。
- 启动：`launch.executable` + `launch.args`，工作目录为版本目录，追加 `--xlqy-content=<versions/<n>/content>` 并设 `XLQY_CONTENT_DIR`（与 `desktop/electron` 外置内容接口一致）；
  启动前自检（类型 + 大小，见 §4.7），不联网。验证并修复：全量哈希，坏文件在 `staging/repair-<n>` 重建后逐个 rename 替换（中断后重跑即可），游戏运行中拒绝。
- UI：安装位置（文本框 + 默认位置）、进度条、已下载/总量、速度、剩余时间、阶段；按钮“开始游戏/安装游戏/更新并开始”“检查更新”“验证并修复”“取消”；错误按类别给中文说明
  （网络、签名、文件校验、磁盘空间、权限、游戏运行中……）。启动时 5 s 超时检查更新，失败显示“离线，未检查更新。可以直接开始游戏。”设置为版本化 `key=value` 文本（未知键失败关闭）。
  `--selftest <dir> [--settings <file>]` 隐藏窗口同时检查 CJK 渲染与界面（按钮中文、`get_state` 实际读取安装状态）。
- WebView2：`main()` 在建任何窗口前调用 `webview2::ensure_before_window`：读 Evergreen 运行时 `pv`（HKLM WOW6432Node / HKLM / HKCU），或检查
  `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER\msedgewebview2.exe`；缺失时弹原生中文 `MessageBoxW`（是=从微软下载 bootstrapper 并 `/silent /install` 后重查；否=退出码 3），自检/CLI 模式只打印中文并退出 3。

#### Phase 2 实测（2026-11-15）

| 项 | macOS arm64（本 Mac） | Windows x64（win-test-host） |
| --- | --- | --- |
| 单元 + 集成测试（AAA，`cargo test --release -p xlqy-launcher-core`） | 35 个全过（22 单元 + 7 安装流程 + 6 恢复/修复/运行/启动） | 同 35 个全过（启动测试用 `.cmd` 替身游戏） |
| 启动器可执行文件 | 4,712,272 B（Phase 0 为 3,151,504 B）；`.app` 4.48 MiB；`.dmg` **2,320,710 B（2.21 MiB）**；`codesign --verify --deep --strict` 通过 | exe 4,936,704 B；NSIS setup **1,921,581 B（1.83 MiB）** |
| `xlqy-launcher-cli` | 1,866,928 B | 2,051,072 B |
| UI 隐藏窗口自检 | PASS（CJK 9/9 + 界面按钮/状态） | PASS；模拟缺 WebView2：CLI 与 GUI 均打印中文说明并以 3 退出，**不再出现英文 “Error” 框** |
| 脚本化 E2E | `launcher/e2e/run_e2e.sh`：**43/43 通过** | `launcher/e2e/run_e2e_windows.sh` + `win_steps.ps1`：**22/22 通过** |

macOS E2E（真实游戏：`package.js --app-only` 的 `XLQY.app` 308 MB + 外置 content 3.4 GB；serve-lib 绑定 Tailscale IP，`http://dev.example.com:9441/...`，跑完已注销）：
v1 = 35,061 条目、192 blob（2.33 GiB 存储），发布 42 s；限速 150 MB/s 首装，41 个 blob 完成时 `kill -9` → 续传 `blobs_from_cache=41`、只下其余 151 个，日志中无任何 blob 被下两次，续传 + 写盘 + 全量校验 42 s；
全量校验 35,061 条目 5 s；由启动器启动真实游戏（隐藏窗口），`[shell] content:` 为已安装的 `versions/1/content`，登录并进入地图；运行中 `status` 报 `running=[1]`、二次启动被拒（游戏运行中），退出后清除；
v2（40 个 PNG 追加字节 + `task_ir.json` 追加换行）增量打包 4 个新 blob（35,897,423 B），篡改其中一个 → 安装以“文件校验失败”退出、`current` 仍为 1、无残留事务与目录；
`before-rename`、`after-rename` 处中断 → `current=1`、journal 未关 → 恢复为 `RolledBack(2)` 且只剩 v1；`after-commit` 处中断 → `current=2` → 恢复为 `FinishedCommitted(2)`；
v2 全量校验通过，v1 作为 previous 保留；v2 阶段**共下载 35,897,423 B = 新 blob 总和**，没有下载任何旧 blob；再次安装为 `up_to_date`；
离线（base URL 不可达，检查以网络错误退出）后启动 v2 并进入地图；最后 UI 自检读到“已安装 0.2.2”。

Windows E2E（Mac 发布 windows-x64 站点，经 Tailscale 由 Windows 上的 CLI 下载；替身游戏 `game.cmd` + 真实 `data/` 与两类资源，约 300–400 MB、22–30 个 blob）：
8 个 blob 完成时 `Stop-Process -Force` → 续传复用 8 个、无重复下载；全量校验通过；启动参数 `--xlqy-content=D:\…\versions\1\content`、`XLQY_CONTENT_DIR` 正确；
篡改 blob 被拒（退出码 12）且 `current` 不变；三个中断点恢复结果与 macOS 相同；v2 阶段只下载了 18 个新 blob（无旧 blob、无重复）；离线启动 v2 成功。
（Windows 的 v2 新 blob 较多是因为两次拷贝之间仓库工作树里的 `assets/pets` 被其他工作改动，与启动器无关。）

剩余差距：`rollout_permille` 灰度、`mandatory_min_build_seq`、存档备份（§5.3）、渠道切换与回滚 UI 未做（启动器自更新与 Setup 模式已在 Phase 3 完成）；
修复只用配置的 base URL（不读指针镜像）；~~运行检测的 pid 记录有 pid 复用风险~~（Phase 3：游戏自持 `.inuse` 锁，pid 只作启动后 60 s 的过渡）；WebView2 bootstrapper 下载后未校验 Authenticode；
HTTP/1.1 而非 HTTP/2；Windows 安装树不支持符号链接（Windows 清单本身没有）；UI 没有原生目录选择器（文本框输入，避免引入 dialog 插件）。

### Phase 3：两平台 + Setup 模式 + 自更新

（Q6 后范围：只做 macOS arm64 与 Windows x64；Linux、Intel Mac 不做。）

- [x] Windows x64 真实游戏：服务端在 win-test-host 原生编译，Electron 在 Mac 上交叉打包，Windows 清单，启动器 Windows E2E 用真实游戏。
- [x] Setup 模式（§4.2）、快捷方式、卸载、Windows HKCU 卸载项；下载页草稿 `dist/site-template/index.html`。
- [x] 启动器自更新（§5.1）：macOS 目录原子交换，Windows 运行中改名；防回滚；N → N+1 → N+2 E2E。
- [x] 游戏 `main.js` 持有 `versions/<n>/.inuse` 的系统锁，运行检测不再依赖 pid。
- [x] 用户日志、根密钥不匹配的专门提示、正式发布构建脚本（协调方 2026-11-15 追加）。
- 验收：在全新用户账户中从浏览器下载 Setup → 安装 → 游玩；启动器从 build N 自更新到 N+1，再到 N+2；卸载后无残留（保留存档除外）。

#### Phase 3 实现说明（2026-11-15）

- **产品参数化**：`ops::Config` / `InstallOptions` / `InstallState` 带 `product`；`remote::fetch_release` 按 `(product, platform)` 选渠道条目；
  一个安装根只接受同一 product 的清单（游戏根装不了启动器清单，反之亦然）。启动器自己的根 `<data>/launcher` 与游戏根各自记录 `seq`（防回放）。
- **安装位置**（`paths.rs`，均为按用户、无需管理员）：

  | | macOS arm64 | Windows x64 |
  | --- | --- | --- |
  | 已装启动器 | `~/Applications/XLQY Launcher.app` | `%LOCALAPPDATA%\Programs\XLQY\XLQY Launcher.exe` |
  | 数据目录 | `~/Library/Application Support/XLQY Games/`（`launcher/`、`xlqy/` 游戏根、`launcher/settings.txt`） | `%LOCALAPPDATA%\XLQY\`（`launcher\`、`game\`） |
  | 用户日志 | `~/Library/Logs/XLQY Launcher/launcher.log` | `%LOCALAPPDATA%\XLQY\logs\launcher.log` |
  | 快捷方式 | `.app` 本身 | 开始菜单与桌面 `仙侣奇缘2 启动器.lnk`；`HKCU\…\Uninstall\XLQY` |
  | 存档（不动） | `~/Library/Application Support/XLQY/save` | `%APPDATA%\XLQY\save` |

  `XLQY_INSTALL_BASE=<dir>` 把以上全部移到 `<dir>` 下（测试用）。
- **启动器清单**：`xlqy-dist build --product launcher`，树里只有一个顶层条目 `XLQY Launcher.app/`（macOS）或 `XLQY Launcher.exe`（Windows），
  `launch` = `XLQY Launcher.app/Contents/MacOS/xlqy-launcher` / `XLQY Launcher.exe`；渠道里与游戏并列（`--set launcher/<平台>=<n>`）。
- **自更新**（`selfupdate.rs`）：`stage` = 对启动器根走完整的下载/校验/事务提交（与游戏同一代码）；`apply` 在已提交版本比**本进程编译进的
  `LAUNCHER_BUILD_SEQ`** 新时才替换；替换前对暂存树全量 SHA-256；旧于本进程的版本只有渠道条目带 `allow_downgrade` 才会替换。
  - macOS：克隆（APFS `clonefile` 整个目录）到 `~/Applications/.XLQY Launcher.app.new`，`renamex_np(RENAME_SWAP)` 原子交换，删掉换出来的旧包；运行中的进程不受影响。
  - Windows：复制成 `XLQY Launcher.new.exe` → 运行中的 `XLQY Launcher.exe` 改名为 `.old.exe` → 新文件改名到位（失败则改回）；
    `--restart` 启动新进程（CLI：`cli post-update`；界面：`--post-update`），新进程等旧进程退出后删 `.old.exe`（最多重试 10 s）。
  - 界面：启动检查成功后后台暂存并替换，显示“立即重启（启动器 x.y.z）”；不点则下次打开生效。游戏清单的 `min_launcher_build_seq` 高于本进程时安装以“启动器版本过旧”拒绝（先自更新）。
- **Setup 模式**（`setup.rs`）：启动器发现自己不是已装副本（且不是 `--selftest`/`--portable`）即进入安装模式：下载渠道的 launcher 版本（不复制自身，
  新字节没有 quarantine/MOTW）→ 放到安装位置 → 写 `settings.txt`（游戏根、渠道、镜像）→ 快捷方式与卸载项 → 启动已装启动器
  （界面：`--continue-install` 自动装游戏；CLI：`cli continue-install`）。Setup 拒绝安装比自己旧的启动器（除非 `allow_downgrade`）。重复运行 Setup 等于一次替换。
- **卸载**：游戏运行中或另一个启动器占用时拒绝；删除快捷方式（按 `launcher/shortcuts.txt` 记录）、HKCU 卸载项、游戏根（及设置里改过的自定义根）、启动器根、
  已装启动器。Windows 上正在运行的 exe 由隐藏 `cmd`（约 2 s 后）删除并删 `Programs\XLQY`。存档从不触碰。Windows“应用和功能”调用 `"XLQY Launcher.exe" --uninstall`
  （原生中文确认框；`--quiet` 静默）。
- **运行检测**：`desktop/electron/inuse.js` 用 libuv 透传的打开标志拿锁——macOS `O_EXLOCK|O_NONBLOCK`（`flock`，与 Rust `File::try_lock` 互斥），
  Windows `UV_FS_O_EXLOCK`（共享模式 0，启动器打开时得到 `ERROR_SHARING_VIOLATION` 即视为运行中）；路径由启动器经 `XLQY_INUSE_FILE` 传入，进程退出（含崩溃）即释放。
  `state/running` 的 pid 只在启动后 60 s 内（游戏拿锁前）有效，pid 复用不再能让版本“永远运行中”。`main.js` 另加 `requestSingleInstanceLock()`（自动化测试设了 `XLQY_SAVE_DIR` 时跳过，避免与正在玩的副本冲突）。
- **Windows 游戏包**：`package.js --app-only --platform win32 --arch x64` 在 Mac 上交叉打包（packager 下载 Windows Electron；不改图标/版本信息所以不需要 wine）。
  服务端 `server.exe` 在 win-test-host 用一次性 schtasks 编译（先 flatc，同一 `CARGO_TARGET_DIR`，`PROTOC=/nonexistent/protoc`；源码需含 `data/ui/dialogue_assets.json`，服务端 `include_str!` 它）。
- **日志**（`logfile.rs`）：每行 `UTC 时间 [pid] 内容`，记录阶段切换、每个 GET 的 URL 与字节数/失败原因、keys/渠道/清单的校验结果、每个 blob、安装/自更新/卸载结果；
  超过 4 MiB 轮转为 `.1`–`.3`。启动器不持有任何秘密（只有公钥），URL 不带凭据。各安装根的 `logs/launcher.log` 保留。
- **根密钥不匹配**：`keys.xsg` 能解析但没有任何一个签名来自本构建内置的根公钥 → 新错误类别 `root-mismatch`（CLI 退出码 23），提示
  “这个启动器版本与下载服务器不匹配，请到官网 https://xlqy.example.com 下载最新的启动器。”；其他签名问题仍是通用“签名校验失败”。
  校验在下载任何清单/blob 之前失败；界面记住该状态，未安装时按钮变为“无法安装”并禁用，不再反复提示下载（已安装的游戏仍可启动）。
- **正式构建**：`launcher/release/build-release.sh <seq> <out>`（macOS）与 `build-release-windows.ps1`（Windows 构建机）只读 `~/.config/xlqy-release/root-ed25519.key.pub`，
  构建后用 `cli roots` 核对内置根 key id = `<root-key-id>` 与 build seq，输出 `setup/XLQY-Setup-macos-arm64.dmg`（卷 “XLQY Setup”，内含 `XLQY 安装程序.app`）、
  `setup/XLQY-Setup-windows-x64.exe`（就是启动器 exe；不发 NSIS，因为 Tauri NSIS 会装到 `%LOCALAPPDATA%\xlqy-launcher` 与 Setup 模式重复）以及 `payload/<平台>/`（启动器渠道条目的输入）。只构建，不签清单、不部署。
- 测试与 E2E 一律用一次性密钥；正式密钥（root `<root-key-id>`、release `83ccf923041ded2e`）只在发布机 `~/.config/xlqy-release/`。

#### Phase 3 实测（2026-11-15）

内容为 PNG 有损重压缩后的当前工作树（`assets/` 1.0 GB；`tools/fix_actor_alpha.py --check` 通过），一次性密钥，serve-lib 绑定 Tailscale IP 的本地站点（跑完已注销），未部署。

| 项 | macOS arm64（本 Mac） | Windows x64（win-test-host） |
| --- | --- | --- |
| 单元 + 集成测试（`cargo test --release -p xlqy-launcher-core`） | 50 个全过（29 单元 + 7 安装 + 6 恢复 + 8 自更新/Setup/卸载/根密钥不匹配） | 同 50 个全过 |
| Electron `pnpm test` | 27 个（含 5 个 `.inuse` 锁） | — |
| 游戏 app-only 包 | `XLQY.app` 308 MB | `app/XLQY/` 416 MB（`server.exe` 31,115,776 B，Windows 原生编译 3 min） |
| 游戏清单 | 32,884 条目，安装 1,448,608,980 B，87 blob / 861,021,423 B | 32,361 条目，安装 1,562,315,549 B，94 blob / 892,448,467 B（内容 blob 与 macOS 共享时只差程序部分） |
| 启动器 | `.app` 4.5 MiB；启动器清单 9 条目 1 blob（约 1.9 MB） | exe 4,997,120 B；清单 1 条目 1 blob |
| 正式 Setup（真实根公钥 `<root-key-id>`，build seq 1） | `XLQY-Setup-macos-arm64.dmg` 2,437,797 B | `XLQY-Setup-windows-x64.exe` 4,997,632 B（未压缩的 exe 本身） |
| Setup → 装启动器 → 交接装游戏 | 25 s（本机回环） | 176 s（经 Tailscale 直连，约 5 MB/s） |
| E2E | `run_e2e_phase3.sh`：**42/42 通过** | `run_e2e_phase3_windows.sh` + `win_p3_steps.ps1`：**40/40 通过（真实游戏）** |

两平台 E2E 覆盖：Setup（Windows 上 Setup 副本带 MOTW `Zone.Identifier`，已装 exe 没有；macOS 已装 `.app` 无 quarantine 且 `codesign --verify --deep --strict` 通过）→ 写设置 → 交接安装游戏；
Windows 开始菜单与桌面快捷方式指向已装 exe、HKCU 卸载项（DisplayName “仙侣奇缘2”，`UninstallString` = `"…\XLQY Launcher.exe" --uninstall`）；
已装启动器启动**真实游戏**（隐藏窗口）：游戏持有 `versions/1/.inuse`，删掉 `state/running` 后仍检测为运行中，二次启动与卸载均以 game-running 拒绝，
登录、进入地图（内容来自安装目录）、“退出游戏”存档，退出后不再运行；启动器 1 → 2 → 3 自更新（macOS 目录交换后签名仍有效、无 `.new` 残留；Windows `.old.exe` 由重启后的新进程删除），
每次只下载 1 个新 blob；同版本再查为 up-to-date；**回放旧渠道指针（seq 更低）被拒**（signature），启动器仍为 3；游戏 build 2 要求 `min_launcher_build_seq=4` 被拒（launcher-too-old），游戏仍为 1；
卸载删除启动器、游戏根、启动器根、用户日志、快捷方式与卸载项，存档保留。

实测中发现并修复：
- macOS 上给 Setup 副本加 quarantine 后从 shell 直接运行，Gatekeeper 仍会评估并弹框（进程被挂起后 SIGKILL）——E2E 不再模拟 quarantine；quarantine/MOTW 只在 Windows 上实测。
- 卸载时 Windows 的用户日志在 `%LOCALAPPDATA%\XLQY\logs`，导致数据目录残留 → 卸载同时删除用户日志目录。
- serve-lib 的 `--timeout` 是路由寿命而不是空闲超时；E2E 需要 `--timeout 6h`，并服务一个不会被替换的父目录（`www/`，不含密钥）。

剩余差距：图形界面的 Setup 模式（窗口内安装 → `--continue-install`）与“立即重启”按钮只做了编译和代码路径复用，E2E 走的是同一核心函数的 CLI 前端；
Windows 的 Setup 是裸 exe（不是 NSIS），缺 WebView2 时由 Phase 2 的自查处理；Windows 快捷方式经 PowerShell + `WScript.Shell` 创建（杀毒软件可能更敏感，可改为 COM `IShellLinkW`）；
Windows 卸载对运行中的 exe 用延迟 `cmd` 删除；没有在“全新用户账户”里实测（用的是测试机现有账户的真实路径）；dmg 未做背景图/“拖到应用程序”布局（Setup 模式不需要拖拽）。

### Phase 4：上线

- [ ] 两段式部署到 `dl.example.com`；beta 渠道 → 稳定观察 → stable。
- [x] 下载页（Gatekeeper/SmartScreen 文字说明；2026-11-20 上线 `https://dl.example.com/`，模板 `dist/site-template/`，stage 自动渲染）。
- [ ] `install.sh`、下载页配图。
- [ ] 存档备份与回滚演练；渠道回滚演练（签发更高 `seq` 指回旧版本）。
- 验收：远端 `verify --base-url` 全量通过；三台测试主机从公网首装与增量成功；回滚演练成功。

### Phase 5：优化（可选）

- [ ] `zstd --patch-from` 补丁 blob；压实策略自动化；R2 镜像；平台签名（Developer ID、Artifact Signing）接入。

---

## 9. 已决定（2026-11-15，用户）

- **Q1**：启动器用 Tauri 2。
- **Q2**：JSON 不再是传输层问题；清单、渠道指针、密钥集必须用 FlatBuffers（`schema/dist/dist.fbs` 的 schema）。游戏 JSON 配置放在不透明 blob 内分发可以。
- **Q3**：只用 Cloudflare 免费版，不用 R2（之前的网页版也只用 Pages）。镜像字段保留为通用扩展点，但不配置 R2。
  - 2026-11-15 复核：用户看过 R2 免费额度（10 GB 存储 / 1000 万次读取 / 免流量费）后仍选 **只用 Pages**，接受 25 MiB 单文件、20,000 文件、不支持 Range 和 §2.2 条款风险。不要再提 R2。
- **Q4**：同意新建分发用的 Pages 项目。部署从 **build-host** 执行，使用那里的 Cloudflare 账号级 token（`~/.config/xlqy-ops/secrets-registry.md` 的 `CLOUDFLARE_API_TOKEN`，覆盖 example.org / example.com / example.org / example.net）。复用现有域名，默认 `dl.example.com`（example.com 已是 XLQY 的域名）。该 token 是否带 Pages 编辑权限需在 Phase 0 用只读 API 调用确认；token 值不得打印或写入仓库。
- **Q5**：不买苹果开发者账号，Windows 也不签名。用户自行允许（macOS「仍要打开」，Windows SmartScreen「更多信息 → 仍要运行」），下载页给出图文说明；不接受的用户就不装。
- **Q6**：只支持 **macOS Apple 芯片（arm64）和 Windows x64**。不支持 Intel Mac，不支持 Linux。

其余问题（Q7–Q11）仍按文档默认方案执行，用户未另行指示。

## 10. 原开放问题（存档）

1. **Q1 启动器技术**（**已决定 2026-11-15：用 Tauri 2**）：接受 Tauri 2（推荐，Setup ≈ 数 MB）吗？若必须 Electron，是否接受“小 Rust stub + Electron 启动器 UI”的混合方案（首装多下约 90 MB，但与游戏共用运行时）？
2. **Q2 JSON 规则范围**：同意“FlatBuffers 清单 + 不透明 zstd blob（内含本机服务端读取的 JSON 声明文件）”符合规则吗？是否在 `AGENTS.md` 加入 §3.1 的范围说明？还是要求先把 `data/` 运行时 JSON 转成 FlatBuffers 再分发？
3. **Q3 付费与条款**：是否保持 Cloudflare Free？约 3 GB × 玩家数的下载流量存在 §2.2 条款风险；是否愿意启用 R2 镜像（或升级 Workers Paid / Pages Pro 以获得 100,000 文件额度与更明确的条款地位）？
4. **Q4 Cloudflare 资源**：批准新建 Pages 项目 `xlqy-dist` 与子域 `dl.example.com` 吗？（不复用 `xlqy-pages-deploy`，以免与网页版争用 20,000 文件额度和部署节奏。）现有 token 已有 Pages 编辑与 DNS 编辑权限，但新建项目／DNS 记录仍需你明确授权。
5. **Q5 平台签名**：是否购买 Apple Developer Program（US$99/年）？Windows 端你所在地区是否符合 Artifact Signing 个人开发者资格（目前仅美国／加拿大），还是走组织身份或 OV 证书，或先接受 SmartScreen 提示？
6. **Q6 首发平台优先级**：Phase 2 先做 macOS arm64，Phase 3 一次覆盖 Windows/Linux/macOS x64，还是 macOS x64 可以不做？
7. **Q7 安装位置**：默认按用户安装（无需管理员）是否可接受？是否需要“为所有用户安装”选项？
8. **Q8 保留策略**：保留最近 10 个 stable、5 个 beta 版本是否合适？更老版本用户强制整体更新可接受吗？
9. **Q9 发布机**：签名与部署在本地发布机上做，还是在独立部署主机上做（Cloudflare token 来源 IP 已允许，但 release 私钥需要放在那里）？root key 的离线保存方式你偏好哪种？
10. **Q10 强制更新语义**：桌面版当前只有本机单机服务端，是否暂时**完全不做强制更新**，只在未来联网玩法上线后启用 `mandatory_min_build_seq`？
11. **Q11 遥测**：是否完全不收集安装成功率／失败原因？（当前设计为零遥测；若需要，只能做匿名、可关闭的计数。）

---

## 附录 A：测量命令（可复现）

```sh
du -sh assets data client/dist-desktop
find assets -type f | wc -l; find data -type f | wc -l
tar cf - assets | zstd -3 -T0 -q -c | wc -c        # 2,848,347,838
tar cf - data   | zstd -19 -T0 -q -c | wc -c       # 6,844,079
tar cf - client/dist-desktop | zstd -19 -T0 -q -c | wc -c   # 7,323,803
zstd -19 -q -c server/target/release/server | wc -c          # 7,321,994
(cd desktop/electron/node_modules/electron/dist && tar cf - Electron.app | zstd -19 -T0 -q -c | wc -c)  # 93,711,896
git diff --name-only -- assets data   # 7,491 existing files, 882,621,661 B vs HEAD (2026-11-15)

# Tauri 2 launcher (Phase 0, §4.1); tauri-cli via: cargo install tauri-cli --version ^2 --locked
cd launcher/crates/xlqy-launcher
CARGO_INCREMENTAL=0 cargo tauri build --bundles app,dmg        # macOS: dmg 1,445,702 B
CARGO_INCREMENTAL=0 cargo tauri build --bundles nsis,msi       # Windows: nsis 1,129,665 B, msi 1,609,728 B
cargo tauri build --bundles nsis --config embed.json           # {"bundle":{"windows":{"webviewInstallMode":{"type":"embedBootstrapper"}}}} -> 2,920,437 B
../../target/release/xlqy-launcher --selftest <dir>            # hidden-window CJK check; writes <dir>/cjk.png + report.txt; exit 0 = PASS
codesign --verify --deep --strict -v ../../target/release/bundle/macos/xlqy-launcher.app
```

## 附录 B：参考

- Cloudflare Pages limits — <https://developers.cloudflare.com/pages/platform/limits/>
- Cloudflare Pages Direct Upload — <https://developers.cloudflare.com/pages/get-started/direct-upload/>
- Cloudflare Pages serving behaviour（缓存、压缩、Range、headers）— <https://developers.cloudflare.com/pages/configuration/serving-pages/>
- Cloudflare Workers limits（Static Assets 对照）— <https://developers.cloudflare.com/workers/platform/limits/>
- Cloudflare Service-Specific Terms（CDN 大文件条款）— <https://www.cloudflare.com/service-specific-terms-application-services/>
- Cloudflare 2023 条款更新（取消 2.8 节）— <https://blog.cloudflare.com/updated-tos/>
- Microsoft Artifact Signing 个人资格讨论 — <https://learn.microsoft.com/en-us/answers/questions/5834570/when-will-azure-artifact-signing-support-australia>
- Artifact Signing GA 报道 — <https://www.devclass.com/security/2026/01/14/code-signing-windows-apps-may-be-easier-and-more-secure-with-new-azure-artifact-service/4079554>
- 现有 Pages 打包器 — 另一个 Pages 打包器仓库（不在本仓库）
