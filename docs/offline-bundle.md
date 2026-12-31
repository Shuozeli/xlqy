# 完整版离线安装包（offline bundle）

> 3.0.6 起，群文件里的完整版 zip 由素材包、程序、更新三种文件代替，见 [`file-packs.md`](file-packs.md)。这里的打包脚本和启动器读取方式保留，仍然可用。

状态：已实现（2026-11-19，启动器 build 3 起生效）。相关：[`installer-launcher-design.md`](installer-launcher-design.md)（内容模型、信任链、安装事务）、
[`dist-deploy-runbook.md`](dist-deploy-runbook.md)（发布站点）、[`deployment.md`](deployment.md)。

## 1. 目的

用户原话：“做一个完整版的一点几G的东西，它还是包含安装器跟游戏的……以后安装器更新，只更新对应变化的东西……我可以自己把这东西直接传在QQ群里，他们直接下，他们就不需要走这个 dl”。

- 每个平台一个文件（Windows x64 一个 `.zip`，macOS arm64 一个 `.zip`），包含 Setup 和**当前已发布版本的全部签名文件**，约 0.9–1 GB；上传到 QQ 群，玩家下载后**不访问 `dl.example.com`** 即可装好启动器和游戏。
- 装好以后与普通安装完全一样：启动器照常检查更新，只下载变化的 blob（已有的增量机制，见 §5）。
- 不签代码（项目决定），不经过 Pages，不改线上指针；打包只读已发布的站点目录。

## 2. 包的内容

payload（`xlqy-payload/`）就是线上站点的一个子集，**逐字节相同、目录布局相同**：

```
xlqy-payload/
  XLQY-PAYLOAD.txt                 标记（key=value 文本，不可信，只用来识别目录和选渠道文件）
  v1/keys.xsg                      root 签名的密钥集
  v1/channels/<channel>.xsg        release key 签名的渠道指针（原样，含其他平台条目）
  v1/manifests/<sha256>.xsg        该渠道本平台的 game 与 launcher 清单
  v1/blobs/<aa>/<sha256>.xblob     这两个清单引用的全部 blob
```

| 文件 | 结构 |
| --- | --- |
| `XLQY-<版本>-完整版-Windows.zip` | `XLQY-<版本>-Windows/XLQY-Setup.exe`、`xlqy-payload/`、`README.txt` |
| `XLQY-<版本>-完整版-macOS.zip` | `XLQY-<版本>-macOS/XLQY 安装程序.app`（payload 在 `Contents/Resources/xlqy-payload`，整包 ad-hoc 重签）、`README.txt` |

- **超过 4 GiB 时拆成几个 zip**（3.0 起，仅 Windows）：`…-完整版-Windows-1.zip`、`-2.zip`……外层文件夹同名，第 1 个有 Setup、标记和一部分 blob，
  其余只有 blob（`launcher/release/split_payload.py`）。玩家解压到同一处就是一个文件夹；资源管理器给每个 zip 各建一个文件夹时，
  Setup 会到旁边找（`offline::other_parts`）。少一个 zip 时，缺的 blob 从网上下载。
- zip 为 STORED（blob 已是 zstd），UTF-8 文件名、固定时间戳；macOS 包记录 unix 权限（解压后 Setup 仍可执行）。zip 内路径只用 ASCII（Windows 资源管理器兼容），外层文件名用中文。
- Setup 默认取自 **payload 自己的已签名 launcher 清单**（解出后逐文件核对 SHA-256），因此与同一渠道发布的启动器逐字节相同；打包工具检查它含 `xlqy-offline-payload-support-1`
  标记（`cli roots` 打印 `offline_payload=`），不含（build ≤ 2）就拒绝打包。
- macOS 把 payload 放进 `.app` 里，是因为带 quarantine 的 app 若未被 Finder 移动过，会被 App Translocation 挂到随机只读路径运行，`.app` 旁边的文件看不见，包内的资源则随包一起挂载。

## 3. 启动器行为（build 3）

### 3.1 找 payload

只有 Setup 模式（运行的不是已安装的启动器）才找：

1. `XLQY_OFFLINE_PAYLOAD=<dir>`（测试；`=off` 关闭自动查找）或 `cli setup --payload <dir>` / `--no-payload`；
2. `<exe 目录>/xlqy-payload`（Windows）；
3. `<App>.app/Contents/Resources/xlqy-payload`，再 `<App>.app` 旁边的 `xlqy-payload`（macOS）。

标记格式未知、字段未知/重复/缺失、平台不符、没有 `v1/keys.xsg` → 忽略 payload（写日志），按普通 Setup 走网络。

### 3.2 信任：与 CDN 完全相同

- payload 的链经 `offline::DirTransport`（只接受 `v1/...` 普通路径）读入，走 `remote::fetch_release_with` 的同一套检查：内置 root 公钥验 `keys.xsg`、release key 验指针与清单、清单摘要/长度、
  `TrustState` 的防回放/防回滚（`seq`、keyset 版本）。指针过期只警告（与离线游玩一致），不阻止安装。
- **blob 只用来“播种”下载缓存**（`download::seed_blobs`）：在 `staging/blobs/` 里以 `<sha>.seed` 临时名 clonefile／硬链接／复制，再完整计算 SHA-256，
  长度与摘要都等于已签名清单才改名为 `<sha>.xblob`；否则删除，记 `seed_rejected`，该 blob 按普通流程从网络镜像下载。解码时 `decode_blob` 再校验一次。
  临时名不用 `.part`：硬链接文件绝不能被断点续传追加写入（否则会写坏用户的 payload）。
- 之后的写入、全量校验、`installed.xst` 提交与网络安装同一条代码路径。

### 3.3 流程

- **Setup**：发现 payload → 渠道取标记里的（除非显式 `--channel`）→ 启动器从 payload 安装（launcher root 同样播种）→ 设置、快捷方式、卸载项 →
  **Setup 进程自己**从 payload 安装游戏（payload 可能在被 translocate 的 Setup 包里，Setup 退出后就不可见，所以不交给已安装启动器）→ 启动已安装启动器（普通模式，照常检查更新）。
  游戏这一步失败（例如 payload 损坏且断网）时，退回原来的交接：已安装启动器 `--continue-install` 走网络，已验证的 blob 留在缓存里不再下载。
- **payload 版本优先**：有 payload 时安装 payload 里的那个版本，不先问网络（离线、慢网都确定、快）。线上若已有更新，装好后的第一次检查就会发现，只下载差异。
- **payload 比本机已接受的指针旧**（例如已装 0.8.0 又运行 0.7.0 完整版）：指针被防回滚拒绝 → 改走网络，blob 仍按哈希从 payload 播种。
- **payload 损坏/缺 blob**：该 blob 从网络下载；断网则安装失败、什么都不提交（缓存里已验证的 blob 保留）。
- **无 payload**：与 build 2 相同（单元测试覆盖）。
- 镜像顺序：清单与 blob 都按“配置的 base → `mirrors.txt` 记住的镜像 → 指针 `base_urls`”的顺序取（与 keys/指针一致，`tests/mirror_order.rs`）。
- 界面：新阶段 `seeding`（“正在从完整版安装包读取”），进度条按字节；Setup 窗口文案“正在从完整版安装包安装游戏（无需下载）……”。

### 3.4 磁盘

峰值 ≈ 解压的 payload（~1 GB）+ 缓存（APFS 克隆 / NTFS 同盘硬链接时几乎为 0，否则 ~1 GB）+ 安装树（~1.5 GB）+ 10%。安装后缓存删除；玩家可以删掉解压目录和 zip。

## 4. 打包

```sh
# 在发布机（Mac）上，对已发布的 release 站点目录（assemble 输出）：
launcher/release/make-offline-bundle.sh --site ~/xlqy-dist-sites/rel-<版本> --out ~/xlqy-offline-bundles/rel-<版本>
#   [--channel stable] [--platform all|windows-x64|macos-arm64] [--root-pub <root .pub>]
```

- 默认 root 公钥 `~/.config/xlqy-release/root-ed25519.key.pub`（只读 `.pub`；不需要任何私钥）。
- 步骤：`xlqy-dist offline-payload`（验证链 → 复制/硬链接本平台 game + launcher 的清单与 blob → 写标记 → `verify_payload` 全量校验：签名、无孤儿、每个 blob 与每个文件摘要 → 解出 launcher）
  → 检查 Setup 支持 payload → 组装目录（macOS：`codesign --force --sign -` 后 `--verify --deep --strict`）→ `zip_bundle.py`（写完 CRC 复检）→ 检查 < 4 GiB → 打印大小与 SHA-256，写 `SHA256SUMS.txt`。
- 暂存目录在 `<out>/.stage-*`（尽量硬链接到站点，不占空间），结束（含失败）即删除。用时约 10 s／平台。
- **前提：渠道里的启动器是 build 3+**（本功能所在版本）。0.7.0 站点的启动器是 build 2，工具会拒绝（测试时用 `--setup-macos` / `--setup-windows` 指定本地构建的 build 3 Setup）。
- 发给玩家时附上 `SHA256SUMS.txt` 里的摘要；QQ 群文件上限按群类型不同，注意单文件大小（现为 ~0.9 GB）。

## 5. 增量更新（已存在，确认）

启动器本来就是增量的（设计 §3.7、`materialize::plan`）：按内容哈希复用已安装文件（克隆/硬链接），FastCDC 段级复用大文件，只下载含新内容的 blob；发布端只把新内容打进新 blob。
因此从完整版装好后，后续更新与线上安装的玩家完全一样。实测见 §6（一个文件变化 → 1 个 blob、20 B）。

## 6. 测试

| 测试 | 内容 |
| --- | --- |
| `dist/crates/xlqy-dist-core/tests/offline.rs` | payload 只含本平台且通过全量校验；站点 blob 被篡改则不生成（无残留）；未知 root 拒绝；解出的启动器逐字节一致、权限 0755 |
| `dist-core` `offline::tests` | 标记往返、BOM/CRLF、未知键/格式/非法渠道名一律拒绝 |
| `launcher-core/tests/offline_payload.rs` | 断网时从 payload 安装（0 个网络请求，payload 不被修改）；损坏 blob → 只下载该 blob；损坏 + 断网 → 不提交；缺 blob → 下载；无 payload 同前；未知 root 签的 payload、被改的指针不被信任；payload 比已接受指针旧 → 走网络；之后一个文件变化只下 1 个 blob；Setup + payload 离线装启动器和游戏 |
| `launcher-core` `offline::tests` | 查找位置（Windows／macOS 包内／包旁）、平台不符忽略、`DirTransport` 拒绝 `v1/` 以外与 `..` |
| `launcher-core/tests/mirror_order.rs` | 清单与 blob 先走配置的镜像，指针 `base_urls` 在后 |
| `launcher/e2e/run_e2e_offline.sh` | macOS 全流程（真实 Tauri 启动器、真实打包脚本与 zip）：见下 |
| `launcher/e2e/run_e2e_offline_windows.sh` + `win_offline_steps.ps1` | Windows（Windows 测试机，SSH 密钥）同样流程，Setup 带 MOTW |

运行（一次性密钥在 `<work>/keys`，站点由 serve-lib 经 Tailscale 提供）：

```sh
X=dist/target/release/xlqy-dist; W=<work>
$X keygen --out $W/keys/root.key; $X keygen --out $W/keys/release.key
(cd launcher/crates/xlqy-launcher && XLQY_LAUNCHER_ROOT_KEYS=$W/keys/root.key.pub XLQY_LAUNCHER_BUILD_SEQ=1 cargo tauri build --bundles app)
mkdir -p $W/launcher-mac && cp -R launcher/target/release/bundle/macos/xlqy-launcher.app "$W/launcher-mac/XLQY Launcher.app"
serve-lib register --route /xlqy-offline-e2e --bind $TAILSCALE_IP --port 9461 --timeout 6h $W/www
launcher/e2e/run_e2e_offline.sh $W http://$TAILSCALE_HOST:9461/xlqy-offline-e2e/site/ $W/launcher-mac
# Windows：同样的密钥在 Windows 上构建 XLQY Launcher.exe，拷回 <dir>/XLQY Launcher.exe
launcher/e2e/run_e2e_offline_windows.sh $W http://$TAILSCALE_HOST:9461/xlqy-offline-e2e/site/ win-test.example.com <dir>
```

### 6.1 实测（2026-11-19）

- 单元／集成：`dist` 52 个测试（新增 9）、`launcher-core` 85 个测试（新增 17）全部通过；`xlqy-launcher`（Tauri）`cargo check` 通过；`export_shell_tables.py --check` 通过。
- macOS E2E（小游戏树，4 个游戏 blob）：**32/32 通过**。断网（`http://127.0.0.1:9/`）Setup 1 s 装好启动器 + 游戏，`blobs_fetched=0`、`blobs_seeded=4`，未交接；
  装后 payload 逐文件 SHA-256 不变、Setup 包签名仍有效、缓存已清；损坏 1 个 blob 的包：`seed_rejected=1 blobs_fetched=1`；无 payload 的 Setup：交接后全部从网络下载；
  发布 game 2（改 1 个文件）后已装启动器 `install`：`blobs_fetched=1 files_written=1 bytes_fetched=20 files_reused=33`。
- 真实规模（rel-0.7.0 站点，macOS，正式 root 公钥；因渠道启动器仍是 build 2，用本地构建的 build 3 代码、`LAUNCHER_BUILD_SEQ=2` 的 Setup 通过 `--setup-macos` 测试）：
  打包 11 s，`XLQY-0.7.0-完整版-macOS.zip` **958,342,155 B（0.89 GiB）**，113 blob；断网 Setup **10 s** 装好（112 个游戏 blob / 946,534,458 B 全部播种，0 下载），
  `verify` 33,456 条目 0 坏，安装树 1.46 GiB，卸载干净。
- Windows E2E（win-test-host，SSH 密钥认证，Windows 上构建的测试 root 启动器）：**22/22 通过**。`Expand-Archive` 解压、Setup 加 MOTW，断网 Setup 2 s 装好，
  `blobs_fetched=0 blobs_seeded=4`，已装 exe 无 MOTW，payload 不变；损坏 blob 只下 1 个；game 2 只下 1 个 blob、写 1 个文件；卸载后测试目录删除，测试前已有的 HKCU 卸载项原样恢复。
- 真实规模 Windows 包（rel-0.7.0，Setup 用测试构建的 build 3 exe 代替，仅测大小与结构）：`XLQY-0.7.0-完整版-Windows.zip` **1,001,647,634 B（0.93 GiB）**，122 blob，236 个 zip 条目。
  Windows 上用正式 root 的真实规模离线安装未单独测（签名链与 macOS 同一代码；Windows 路径由上面的 E2E 覆盖）。

### 6.2 首个正式完整版（rel-0.8.0，2026-11-20，启动器 build 3，正式 root 公钥）

- `make-offline-bundle.sh --site ~/xlqy-dist-sites/rel-0.8.0 --out ~/xlqy-offline-bundles/rel-0.8.0`：两个平台共 21 s，Setup 取自渠道里的 build 3 清单（不再需要 `--setup-*`）。
  - `XLQY-0.8.0-完整版-macOS.zip`：964,553,454 B（0.90 GiB），117 blob（游戏 116 + 启动器 1），236 个 zip 条目，SHA-256 `2d90a8a8d44d74e694b5610fc4b737929143e5c5168ba7f060cd6fd83db4dcad`。
  - `XLQY-0.8.0-完整版-Windows.zip`：1,008,315,696 B（0.94 GiB），126 blob（游戏 125 + 启动器 1），241 个 zip 条目，SHA-256 `586a803fc180814187ac978c32e6fc83d3031f3d26a32940c301961eadb63acd`。
- macOS（本 Mac，`ditto -x -k` 解压，`XLQY_INSTALL_BASE` 指向临时目录，`--base-url http://127.0.0.1:9/ --fetch-attempts 1` 让源站不可达）：Setup **10 s** 装好启动器 3 与游戏 build 10，`game_from_payload=true`、`blobs_seeded=116`（952,725,504 B）、`blobs_fetched=0`、`seed_rejected=0`，未交接；`verify` 33,457 条目 0 坏；payload 逐文件 SHA-256 不变、Setup 包与已装启动器 `codesign` 通过；已装启动器离线模式进杭州城、`退出游戏` 存档；卸载干净。
- Windows（win-test-host，正式 root）：zip 已拷到 `D:\xlqy-rel10\bundle-win.zip`（SHA-256 一致），**未能测**：这台机器的 64 位 `powershell.exe` 当天 09:29 UTC 起启动即崩溃（退出码 0xC0000005；32 位 PowerShell 正常，同时有 SYSTEM 的 `setup.exe` 在运行，疑似系统更新），而 Setup 建开始菜单/桌面快捷方式要调用 `powershell.exe`，失败即中止（公网 Setup 同样在这一步停下）。PowerShell 恢复后按 §6 的 `win_offline_steps.ps1` 思路重跑。
- 发现：快捷方式失败会让整个 Setup 失败。PowerShell 被组策略禁用或损坏的玩家机器上也会这样；以后的启动器版本可以把快捷方式改成“失败只记日志”。

### 6.3 启动器 4 的完整版（rel-0.8.0-l4，2026-11-20，启动器 0.3.1 / build 4，正式 root 公钥）

- `make-offline-bundle.sh --site ~/xlqy-dist-sites/rel-0.8.0-l4 --out ~/xlqy-offline-bundles/rel-0.8.0-l4`：两个平台共 26 s；游戏内容与 6.2 相同，只换了启动器。旧的 `~/xlqy-offline-bundles/rel-0.8.0/` 已删除，以免上传旧包。
  - `XLQY-0.8.0-完整版-macOS.zip`：964,553,362 B（0.90 GiB），117 blob，SHA-256 `e22fd998d5a7d14c58f17968e65c083df7e466b100bd9b1abeb2c384bf39919b`。
  - `XLQY-0.8.0-完整版-Windows.zip`：1,008,323,769 B（0.94 GiB），126 blob，242 个 zip 条目，SHA-256 `3da3c9028115db7db5496739788c229852848e2987192c1b16348f4b263c9b62`。
- macOS（`ditto -x -k`，`--base-url http://127.0.0.1:9/ --fetch-attempts 1`）：Setup 包与已装启动器 `codesign` 通过；Setup 10 s 装好启动器 4 与游戏 build 10，`game_from_payload=true`、`blobs_seeded=116`（952,725,504 B）、`blobs_fetched=0`、`seed_rejected=0`；`verify` 33,457 条目 0 坏；卸载干净。
- **Windows（首次用正式 root 实测）**：zip 拷到 Windows 测试机 `D:\xlqy-l4\bundle-win.zip`（SHA-256 一致），`Expand-Archive` 4 s，Setup 加 MOTW，断网 Setup 66 s 装好启动器 4（0.3.1）与游戏 build 10：`game_from_payload=true`、`blobs_seeded=125`（996,344,725 B）、`blobs_fetched=0`、`seed_rejected=0`，开始菜单/桌面快捷方式 2 个（这台机器的 64 位 PowerShell 仍崩溃，快捷方式由启动器直接创建），HKCU 卸载项写入；`verify` 32,934 条目 0 坏；卸载后 exe、游戏根、卸载项都不在。6.2 的“快捷方式失败让 Setup 失败”已在启动器 4 修复。

### 6.4 0.8.2 的完整版（rel-0.8.2，2026-11-20，游戏 0.8.2 / build 11，启动器 0.4.0 / build 5，正式 root 公钥）

- `make-offline-bundle.sh --site ~/xlqy-dist-sites/rel-0.8.2 --out ~/xlqy-offline-bundles/rel-0.8.2`：两个平台共 20 s。旧的 `~/xlqy-offline-bundles/rel-0.8.0-l4/` 在两个平台都验证通过后删除。
  - `XLQY-0.8.2-完整版-macOS.zip`：972,750,266 B（0.91 GiB），121 blob（游戏 120 + 启动器 1），243 个 zip 条目，SHA-256 `46a088ab534f18b565e50672f13307c5d83867bfbc887c4e151b4d886f22741e`。
  - `XLQY-0.8.2-完整版-Windows.zip`：1,012,864,494 B（0.94 GiB），129 blob（游戏 128 + 启动器 1），247 个 zip 条目，SHA-256 `47718a2af10a1a3e7b494f3a0fd0adda5b75755da239dbded979ebfed9e6ae31`。
- macOS（`ditto -x -k`，`XLQY_INSTALL_BASE` 指向临时目录，`--base-url http://127.0.0.1:9/ --fetch-attempts 1`）：Setup 包与已装启动器 `codesign` 通过；Setup 10 s 装好启动器 5（0.4.0）与游戏 build 11，`game_from_payload=true`、`blobs_seeded=120`（960,469,057 B）、`blobs_fetched=0`、`seed_rejected=0`；`verify` 33,457 条目 0 坏；离线模式进杭州城、`退出游戏` 存档；卸载干净。
- Windows（测试机，zip 经 scp 拷过去 SHA-256 一致）：`Expand-Archive` 4 s，Setup 加 MOTW，断网 Setup 106 s 装好启动器 5（ProductVersion 0.4.0）与游戏 build 11：`game_from_payload=true`、`blobs_seeded=128`（1,000,502,617 B）、`blobs_fetched=0`、`seed_rejected=0`，快捷方式 2 个，已装 exe 无 MOTW；`verify` 32,934 条目 0 坏；payload 逐文件 SHA-256 不变；卸载后 exe、游戏根、HKCU 卸载项都不在。
- 本机预览（给用户下载上传 QQ 群）：serve-lib 路由 `/xlqy-bundle`、端口 9462、7 天，`http://dev.example.com:9462/xlqy-bundle/<URL 编码的文件名>`（HEAD 200，`Range` 206）。

### 6.5 0.8.3 的完整版（rel-0.8.3，2026-11-20，游戏 0.8.3 / build 12，启动器 0.4.0 / build 5，正式 root 公钥）

- `make-offline-bundle.sh --site ~/xlqy-dist-sites/rel-0.8.3 --out ~/xlqy-offline-bundles/rel-0.8.3`：两个平台共 23 s。旧的 `~/xlqy-offline-bundles/rel-0.8.2/` 在两个平台都验证通过后删除。
  - `XLQY-0.8.3-完整版-macOS.zip`：972,351,118 B（0.91 GiB），121 blob（游戏 120 + 启动器 1），243 个 zip 条目，SHA-256 `f00ffcd17204844771a626d006d3887d33b224d008e657a619b9134272023d38`。
  - `XLQY-0.8.3-完整版-Windows.zip`：1,011,288,121 B（0.94 GiB），129 blob（游戏 128 + 启动器 1），249 个 zip 条目，SHA-256 `7eff51404efbc5515e12f87abf7dd83638bea9361eec93b5faa8cae5c67afe5f`。
- macOS（`ditto -x -k`，`--base-url http://127.0.0.1:9/ --fetch-attempts 1`）：Setup 包与已装启动器 `codesign` 通过；Setup 10 s 装好启动器 5 与游戏 build 12，`game_from_payload=true`、`blobs_seeded=120`（960,069,789 B）、`blobs_fetched=0`、`seed_rejected=0`；`verify` 33,458 条目 0 坏；离线模式进杭州城、`退出游戏` 存档；卸载干净。
- Windows（测试机，zip 经 scp 拷过去 SHA-256 一致）：Setup 加 MOTW，断网 110 s 装好启动器 5（ProductVersion 0.4.0）与游戏 build 12：`game_from_payload=true`、`blobs_seeded=128`（998,925,740 B）、`blobs_fetched=0`、`seed_rejected=0`，快捷方式 2 个，已装 exe 无 MOTW；`verify` 32,935 条目 0 坏；payload 不变；卸载后 exe、游戏根、HKCU 卸载项都不在。
- 本机预览：serve-lib 路由 `/xlqy-bundle`、端口 9462、7 天，`http://dev.example.com:9462/xlqy-bundle/<URL 编码的文件名>`（HEAD 200，`Range` 206）。

## 7. 已知限制

- Windows 用户若在资源管理器里不解压直接双击 zip 中的 exe，Explorer 只把 exe 解到临时目录，看不到 payload，于是按普通 Setup 从网络下载（功能正常，只是没省流量）。README 第一条就是“先解压”。
- 完整版装的是打包时的版本；之后的更新照常走网络（只下差异）。
- 不做自解压 exe：需要第三方 SFX 模块，且 1 GB 的未签名 exe 更容易被杀毒软件拦截、首次运行扫描更久。
