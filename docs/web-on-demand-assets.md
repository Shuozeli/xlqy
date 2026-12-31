# Web / Electron 按需加载资源（on-demand assets）— 2026-11-19

目标：在做正式网页版之前，让同一个 Bevy WASM 客户端（`client/`）既能在浏览器里、也能在 Electron 里
**只在需要时**从远端静态源拉取资源（当前屏幕、当前地图、可见实体、正在显示的 UI），绝不在启动时下载全部资源；
桌面版现有的“本地内容目录离线打包”模式保持不变，并新增“远端按需”选项，为以后的瘦客户端做准备。

相关代码：

| 部分 | 位置 |
| --- | --- |
| 类型化内容索引（二进制，非 JSON） | `client/src/platform/package_assets/content_index/` |
| 流式策略（LRU、合并请求、并发闸门、重试、持久化账本、统计） | `client/src/platform/package_assets/stream/` |
| 浏览器适配（fetch、IndexedDB、Bevy/egui 加载器、地图预取） | `client/src/platform/web/package_source/` |
| 传送点目的地预取 | `client/src/game_render/map/prefetch/portal.rs` |
| Electron 远端模式 | `desktop/electron/remote_assets.js`、`main.js` |
| 静态源导出 + 索引生成 + 打包（v2，`--pack`） | `tools/web_assets/export_web_assets.py` |
| 打包源的目录分片 / 取包解包（v2） | `client/src/platform/package_assets/content_index/shard.rs`、`package_assets/stream/packed.rs`、`web/package_source/packed.rs` |
| 网页版部署目录（WASM 分片、`_headers`、校验）与部署 | `tools/web_assets/{build_web_client.sh,web_deploy_tree.py,deploy_web_client.sh}`、`web-companion/scripts/deploy_web_pages.py` |
| 测量 / E2E | `client/test/on-demand-assets-pwright.py`、`client/test/cdp-network-recorder.mjs`、`server/crates/server/tests/on_demand_assets_pwright_e2e.rs` |

## 1. 测量方法

- 浏览器：Docker 无头 Chromium（`tools/e2e/headless-chrome.sh start`，`127.0.0.1:9223`）+ pwright，只附着在本任务自己打开的标签页（按 target id）。
- 网络数据来自 CDP `Network.*` 事件（`cdp-network-recorder.mjs`）：每个请求的开始/结束时间、状态码、
  `encodedDataLength`（实际网络字节）。整个过程 **关闭 HTTP 缓存**，开始前用 `Storage.clearDataForOrigin`
  清空该源的 IndexedDB，保证“冷启动”的每个字节都来自网络。
- 静态源：serve-lib 绑定 Tailscale IP，同一端口提供 `/xlqy-bevy-native`（Web 包）与 `/assets`。
  “之前”用原始 `assets/`，“之后”用 `export_web_assets.py` 导出的无 JSON 目录（`.json` 一律 404）。
  serve-lib 不压缩、不发缓存头，所以 WASM 按原始大小计。
- 服务端：`ProductionServer::spawn_with_world` + `on-demand-assets.world.json`
  （两个账号：一个在杭州城中心 (9568,11248)，一个在天目山传送点旁 (544,327)）。
- 场景（每段从开始到“无在途请求且 2.5 s 无新请求”为止）：
  1. **startup**：打开页面到登录界面空闲；
  2. **login**：输入账号密码到角色列表；
  3. **enter_city**：进入游戏到杭州城渲染完成（`map.ready`、所有角色精灵加载完、无失败）；
  4. **relog_portal**：重新加载页面，第二个账号在传送点旁登录（内存缓存清空）；
  5. **map_change**：走进杭州城→天目山传送区域，到天目山渲染完成；
  6. **warm_reload**：再刷新一次页面（模拟老玩家再次进入）。
- 资源全集：`assets/` 中可被服务的文件 **30,704 个，983,815,021 B（938.2 MiB）**（不含 JSON）。

## 2. 改动前（基线，85e9eff78）

| 场景 | 请求 | 网络字节 | 其中资源 | 同一页面内重复下载 |
| --- | ---: | ---: | ---: | ---: |
| startup | 57 | 37.94 MiB（WASM 34.98） | 53 / 2.96 MiB（标题音乐 2.66） | 0 |
| login | 4 | 0.17 MiB | 4 / 0.17 MiB | 0 |
| enter_city | 520 | 23.07 MiB | 520 / 23.07 MiB（角色图集 178 次 13.66 MiB） | **138** |
| relog_portal | 645 | 62.47 MiB | 641 / 27.49 MiB | **258** |
| map_change | 248 | 22.79 MiB | 247 / 22.79 MiB（角色图集 207 次 21.01 MiB） | **191** |
| warm_reload | 630 | 67.58 MiB | 626 / 32.60 MiB | **259** |

结论：

1. **客户端本来就基本是按屏幕懒加载的**：地图瓦片只取视口 + 768 px 光环（上限 512 张），场景物件按视口裁剪，
   角色图集按可见实体请求，技能特效只预载快捷栏上的整套（有字节上限），UI 图片按显示请求；
   类型化注册表、玩家/坐骑声明、地图索引都在构建时编进 WASM，没有“列出所有文件”的运行时清单，也没有启动时预载全部资源。
   登录 + 进杭州城下载 23.2 MiB，占全集 **2.5%**。
2. **真正的浪费是重复下载**：同一张角色图集在第一次下载完成前，被该角色每一帧的生成请求各自再取一次
   （`FileCache` 只在下载完成后才命中）。整次运行传输 222.5 MB，其中去重后只有 61.7 MB；
   单张敌人图集最多被下载 60 次。地图切换 22.8 MiB 里绝大部分是这种重复。
3. **没有持久缓存**：serve-lib / 未来 CDN 不带缓存头时，每次打开页面都要重新下载所有已见资源（warm_reload 32.6 MiB）。
4. **没有失败重试**：任何一次网络抖动都会让该帧永久失败。
5. 启动成本主要是 WASM 本身（36.5 MB 原始，gzip 11.2 MiB）：其中约 4 MB `cjk.ttf`、1.8 MB 点阵字体、
   约 3–4 MB 类型化注册表/声明。资源侧真正的启动下载只有登录界面图片和标题音乐。

## 3. 设计

### 3.1 统一的资源流（浏览器 / Electron 页面）

浏览器构建现在与打包后的原生客户端一样使用 `xlqy://` 包资源源：`static_asset_base()` 在 WASM 上返回
`xlqy://static`，所有 Bevy 图片（瓦片、场景物件、角色帧、技能、UI 世界图片）和 egui 图片都经过
`platform/web/package_source/stream.rs` 的同一条路径（`static_origin()` 仍是页面的 `asset-base` HTTP 源）：

1. **内存 LRU**（96 MiB，命中刷新；`stream/lru.rs`）；
2. **合并在途请求**：同一个文件同时只有一个领头请求，其余等待结果（`stream/flight.rs`），
   领头失败时跟随者得到同样的错误，不各自再下载；
3. **持久化存储**（IndexedDB `xlqy-assets`，512 MiB 上限，LRU 淘汰；`store.rs` + `stream/ledger.rs`）。
   选 IndexedDB 而不是 Cache Storage，是因为测试源与 Electron 的 `http://xlqy.local` 都不是安全上下文，Cache API 不可用；
4. **网络**：并发闸门 12 个请求（`Gate`），失败按 `stream/retry.rs` 分类：404/410 立即失败（不回退到任何别的路由），
   网络错误 / 408 / 429 / 5xx 重试 3 次（250 ms、1 s、3 s）。
5. **统计**：渲染报告 `xlqy_render().asset_stream`（请求、内存命中、合并、存储命中、实际下载、字节、重试、失败、峰值并发、淘汰数）。

占位：加载中的图片沿用已有行为（角色未就绪时不画错帧、egui 图片 Pending 时不画），不会画出错误内容；
音频（HTML `<audio>`）不能读 `xlqy://`，音效用 `media_url()` 直接从 HTTP 源流式播放，
**背景音乐**改为经资源流取字节后用 object URL 播放，因此会进入持久化存储。

### 3.2 类型化内容索引（`assets/content-index.bin`，非 JSON）

由 `tools/web_assets/export_web_assets.py` 生成，格式 v1（小端）：

```
"XLQYWIX1" | version u32=1 | 目录数 u32 | 文件总数 u32 | 字节总数 u64 | release 摘要[16] | 条目区 FNV-1a 64
条目：路径长度 u16 | 目录路径 UTF-8 | 文件数 u32 | 字节数 u64 | 目录内容摘要[16]（BLAKE2b-128）
```

- 每个**目录**一条（当前 304 个目录，索引 16 KB），条目按 UTF-8 字节严格排序；
  魔数、版本、截断、未排序、不安全路径、合计不符、校验和不符一律整体拒绝（fail closed）。
- 持久化键 = `目录摘要前 8 字节 hex / 相对路径`：新版本里某个目录有任何文件变化，只有该目录的缓存失效；
  启动时删除不再“当前”的键。没有有效索引时只是不持久化，加载照常。
- 同一个 fixture（`content_index/fixture-v1.xwix`）由 Python 生成、Rust 和 Node 两端解码，保证三方格式一致。

**v2（打包源，`export_web_assets.py --pack`，Cloudflare Pages 用）**：头部同 v1（version=2），
每个条目在末尾追加 `分片摘要[16] | 分片字节数 u32`。分片 `assets/index/<摘要hex>.xwis` 描述一个目录：

```
"XLQYWIS1" | version u32=1 | 文件数 u32 | 包数 u32 | 目录内容摘要[16] | 正文 FNV-1a 64
包：包摘要[16] | 包字节数 u32                                     （包数 次）
文件：名字长度 u16 | 文件名 | 大小 u32 | 内容 FNV-1a 64 | 包序号 u32（0xFFFFFFFF = 单文件）| 偏移 u32
```

- 单文件仍在原路径 `assets/<目录>/<文件名>`（音频 `<audio>`、Electron 都直接按 URL 取）；
  打包的文件在 `assets/packs/<摘要hex>.xpk` 里（成员按文件名顺序直接拼接，没有包头）。
  包名 = BLAKE2b-128(目录 + 成员文件名 + 字节)，分片名 = BLAKE2b-128(分片字节)：内容不变名字就不变，可以 `immutable` 缓存；
  名字里带成员信息，所以两个字节相同的包（重复图片）也是两个 URL，一个包 URL 永远只解出一组文件。
- 解码同样 fail closed：分片必须正是根索引写的那个（长度、目录摘要、文件数、字节数），文件名严格排序且不含 `/`，
  每个打包文件必须落在包内，且包内成员加起来正好是包长；取回的包长度不对或任何成员 FNV 不符，整包作废（不回退到单文件 URL）。
  打包源里索引没列出的文件直接 404 式失败。
- 客户端（`stream::file()` 接口不变）：内存 LRU → 合并 → IndexedDB（键仍是 `目录摘要/相对路径`）→ 网络。
  网络一步在 v2 下变成：取该目录分片（每页一次、合并、以 `index/<摘要>` 存入 IndexedDB）→ 单文件按原 URL 取并核对 FNV，
  打包文件取整包（同一包同时只取一次）、核对后把**所有成员**放进内存 LRU 和 IndexedDB，其它成员之后都不再走网络。
  渲染报告 `asset_stream` 新增 `packed_origin`、`shard_fetches`、`pack_fetches`、`unpacked_files`。
- 内容索引现在总是加载（打包源离不开它）；`asset-store=off` 只关 IndexedDB。Electron 远端模式
  （`remote_assets.js`）也读 v2 根索引，把 `index/`、`packs/` 按内容名缓存在 `_content/` 下。
- v2 fixture：`content_index/fixture-v2/{root.xwix,maps.xwis,tiles.xwis,tiles.xpk}`，
  由 `tools/web_assets/test_export_web_assets.py --write-fixture` 生成，Rust（`v2_tests.rs`）与 Node 测试共用。

### 3.3 预取（有上限）

- **传送点目的地**：角色距离地图出口标记（`SnapPortal`）1,200 px 内时，后台预取目的地图的类型化地图帧（`.fbs`）
  和小地图 `.jpg`；每次停留在一张地图上最多 3 个目的地，每个只取一次（`game_render/map/prefetch/portal.rs`）。
  瓦片、场景物件仍按视口加载。
- **自己的角色**：沿用已有 `preload::player_frames`（站立/跑/施法/攻击/跳跃 8 方向，坐骑状态用骑乘形态，上限 480 帧），
  以及快捷栏技能的整套特效（`preload::skill_effects`，单套字节上限）。

### 3.4 Electron

- 默认不变：`/assets/` 从本地内容目录读（离线 / 在线都可用）。
- 新增 `--asset-origin=<url>`（或 `XLQY_ASSET_ORIGIN`）：`/assets/` 改为按需从该静态源拉取（`remote_assets.js`），
  页面仍以 `http://xlqy.local` 为源（无需 CORS），主进程负责：
  - 启动时取 `content-index.bin`，磁盘缓存 `userData/asset-cache/<目录摘要>/<相对路径>`，摘要变化的目录整体删除，
    超过 2 GiB 按最近使用时间淘汰；
  - 同一文件并发请求合并为一次；与浏览器相同的重试分类；JSON、路径穿越直接 404，不访问远端；
  - 在线模式 + 远端资源时**不需要本地内容目录，也不需要服务端二进制**（瘦客户端）；离线模式仍需 `data/` 给本机服务端。
- 页面参数 `asset-store=off`：Electron 自己负责持久化，页面不再写 IndexedDB。它**只**管 IndexedDB。
- 页面参数 `asset-source=local|remote`（和 `desktop-shell=electron` 一起）：`local` 时页面通过 preload 的
  `window.xlqyDesktop` 直接读本地内容目录（不走 `fetch`、不读内容索引）；`remote` 时和网页一样读内容索引、并发 16，
  只是不写 IndexedDB。

示例：

```sh
# 在线 + 远端按需资源（无需本地内容目录）
XLQY.app/Contents/MacOS/XLQY --online --asset-origin=http://dev.example.com:9462
```

### 3.5 加载进度条（2026-11-19）

- **启动进度条**（页面，`client/web/loading.js`，由 trunk 内联进 `client/index.html` 的 `#xlqy-loading`）：
  黑底、金色标题与细进度条，字号 `clamp(14px, 2.4vmin, 18px)`，手机与桌面都可读；不拦截输入（只有“重试”按钮可点）。
  阶段：**下载游戏**（部署页由 `web_deploy_tree.py` 生成的 `xlqyWasm` 交给 `xlqyLoading.wasm(parts, total)`：
  各 WASM 分片以流方式读取，按实际收到的字节显示，拼接后核对总长；服务器压缩后传输，所以页面另写 `xlqy-wasm-packed`（各分片 gzip 后的总长，与 brotli 相差约 5%），
  显示的是路上真正要下的量 “约 3.1 / 16.5 MB”，以及速度和剩余时间；不到 1 MB/s 时写 KB/s）→
  **加载资源索引**（客户端 `stream::warm_up` 启动时即加载内容索引）→ **启动中** → 客户端画出第一帧且资源流就绪后调用
  `xlqyLoading.done()`，淡出并移除（`platform/web/package_source/startup.rs`）。进度只增不减（下载占 0–85%）。
  手机（`(pointer: coarse)` 且屏幕短边不到 600 CSS 像素；不含平板、触屏笔记本和 Electron）在下载任何大文件之前先看到
  “手机请下载安装版”（`client/web/phone_gate.js`）：说明安装包约 1.3 GB、在 QQ 群文件里，链接到官网下载页；
  点“仍要用网页版”才开始下载，记在 `localStorage` 的 `xlqy.phone-web`。苹果手机看到的是“苹果手机还没有安装版”，链接到电脑版下载页，不提安卓安装包。
  语言规则与客户端相同：`?locale=` → 记住的 `xlqy.locale` → 浏览器语言（`zh*` 中文，否则英文）→ 默认中文。
  分片下载失败、长度不符或启动崩溃（winit 故意抛出的 control-flow 异常除外）显示“加载失败，请检查网络后重试”和“重试”（刷新页面）。
  浏览器太旧时显示“这个浏览器太旧……请用新版的 Edge 或 Chrome，或者下载电脑版”，不再叫玩家检查网络，也不给备用线路：
  没有 WebAssembly 引用类型（Chromium 低于 96）的，下载之前就说；读不懂页面脚本（顶层 `await`，Chromium 低于 89）的，出现语法错误时说；
  连 `loading.js` 都读不懂的，由 `client/index.html` 里紧跟着的一小段旧写法脚本说。
  未经 `finish` 的 trunk 页面（开发用）由 wasm-bindgen 自己取 WASM，只显示阶段、不显示字节。
  `verify` 拒绝没有该进度条的部署页。
- **游戏内进度条**（egui，`screen_ui/asset_progress`）：屏幕上沿居中一条 220×17（源坐标）的半透明条：
  “正在下载游戏资源 · 还需约 40 秒”“3/12 个文件 · 1.5/4.0 MB” + 2 px 金色进度；剩余时间按本批的平均速度算，
  前 3 秒和不到 5 秒时不写。数据来自资源流的网络请求（单文件、分片、包；内存/IndexedDB 命中不算），
  记账在 `package_assets/stream/progress.rs`：空闲 600 ms 后的第一个请求开始新批次，期间开始的请求都算进同一批；
  已知大小（打包源的单文件 / 分片 / 包）按字节算进度，否则按请求数；批次结束后停留 600 ms 再隐藏。
  只用图层画笔绘制、不登记交互区域，从不拦截输入。渲染报告 `asset_stream.progress`（`visible`、`batches`、`last_batch`）供 E2E 断言。
- **Electron**：远端资源模式（`--asset-origin`）页面参数 `asset-progress=on`，显示同样的游戏内进度条；
  内置资源模式传 `asset-progress=off`（全部是本地文件，不显示）。原生客户端没有进度条。
- 新字符串的英文为锁定条目（`data/i18n/en/ui.client.json`，status `locked`）；页面文字在 `loading.js` 里自带中英两份。
- 测试：`stream/progress_tests.rs`（字节/请求记账、批次重置、空闲隐藏）、`screen_ui/asset_progress/tests.rs`（文字与语言）、
  `node --test client/web/phone_gate.test.mjs`（哪些设备看到手机提示、记住选择）、
  `node --test client/web/loading.test.mjs`（语言、字节进度、阶段、失败重试、历史）、`tools/web_assets/test_web_deploy_tree.py`；
  按需 E2E（`on-demand-assets-pwright.py --assert`）另断言启动条显示递增字节并在首帧后移除，换图时游戏内进度条出现、空闲后隐藏。

### 3.6 登录静态目录资源（2026-11-22）

登录时的 `S2cCatalogue`（物品、技能、实体外观、任务查询、配方定义及该语言的名称表）
约 1.9 MB，占进入游戏流量的 98%，且在两次发布之间不变。现在它是构建资源：

- 构建：`server --data data --export-catalogue assets` 写出
  `assets/catalogue/<zh-cn|en>.fbs`（FlatBuffers `CatalogueAsset`：格式版本、语言、
  内嵌帧的 FNV-1a 64 哈希、与服务端发送字节完全相同的 `S2cCatalogue` 帧）。
  `tools/web_assets/build_web_client.sh`（`--server` / `--no-catalogue`）与
  `desktop/electron/build_release_server.sh` 会执行这一步；目录已加入 .gitignore。
- 客户端：登录前经资源流（内存 → IndexedDB → 网络；Electron 读本地内容）读取该文件，
  校验格式/语言/哈希/帧类型后安装，并在 `C2sLogin/C2sRegister/C2sResume/C2sSetLocale`
  的追加字段 `catalogue_hash` 中报告哈希。校验失败时拒绝登录并提示（fail closed）；
  构建中没有该文件时报告 0。
- 服务端：启动时每种语言只编码一次目录；哈希相同则不再发送，否则（旧客户端、
  过期资源、其他语言）照旧发送完整帧。

### 3.7 有损线路与备用源（2026-11-25）

部分运营商到 CDN 的线路丢包严重（TLS 握手超时、首字节超时、中途断开），而网页版启动要下几十 MB 的 WASM 分片和资源包，
任何一个请求卡住都会让页面停在进度条上。现在启动加载器（`client/web/loading.js`）与资源流（`platform/web/package_source`）都按“线路会坏”处理：

- **期限**：WASM 分片有响应头期限（12 s）与停顿期限（15 s 无新字节即中止）；JS 胶水模块每次导入 30 s；
  资源请求整次期限 = 20 s + 预期大小 / 24 KiB/s（未知大小 30 s，上限 300 s，`stream/origins.rs` 的 `deadline_ms`），由 `AbortController` 中止。
- **重试**：分片每个最多 8 次（等待 0.5/1/2/4/8 s）；资源请求等待 0.25/1/2/4/8 s（`stream/retry.rs`）。
- **换源**：每次重试换到下一个源：页面自己的源（CDN）在前，然后是页面 `xlqy-mirror-bases`（或 `?mirror-bases=`）列出的镜像（同一棵部署树）。
  一个请求在镜像上成功后，新请求先走该镜像 2 分钟再回到主源（`stream/origins.rs`），所以 CDN 线路坏掉时不会每个文件都先等一次超时；
  镜像的 404 不算最终结果（镜像可能未同步），只有主源的 404 是。渲染报告 `asset_stream.mirror_fetches` 计数。
- **续传**：分片已收到的字节保留，下一次请求带 `Range: bytes=N-`；源回 206（且 `Content-Range` 起点对）就接着收，回 200 就从头收（Pages 不支持 Range，镜像支持）。
  浏览器对带 Range 的请求自动用 `Accept-Encoding: identity`，所以偏移量与解码后的字节一致。
- **并行**：分片在加载器安装时就并行开始（页面 `xlqy-wasm-parts` 列出路径与大小，不再用 `<link rel=preload>`，否则会下两遍），与胶水模块导入同时进行。
- **失败界面**：所有尝试用完后显示“加载失败”和“重试”按钮；下载阶段的重试在页面内继续（已收字节保留，不刷新），启动阶段的失败才刷新页面。
  页面 `xlqy-fallback-entry` 指向备用入口页（镜像上的同一页面）时，失败界面还显示“切换备用线路”链接（在备用页上不显示）。
- **镜像**：`tools/web_assets/sync_web_mirror.sh`（由 `deploy_web_client.sh` 在上传 Pages 之前调用）把同一棵树发布到镜像主机：
  硬链接的发布目录 + WASM/JS 的 gzip 旁文件（Caddy `precompressed gzip`，镜像不做实时压缩）、原子切换 `current`、保留最近 3 个发布，
  最后经 HTTPS 校验页面与分片逐字节一致、CORS 头存在、Range 返回 206。
  镜像主机可能就是游戏服务器，所以默认最多 150 KB/s（`--rate`），只传内容变了的文件（每次发布的内容清单记在部署机的 `mirror-lists/`），
  要传的超过 300 MB 就一个字节都不传、先停下（`--most-mb`）。`--upload-only` 只上传、不切换；镜像还没有清单时用 `--record` 补一份。镜像只在 CDN 失败后被使用，带宽开销只来自这部分玩家。
  Caddy 配置见 `server/deploy/online/Caddyfile`（`/web/` 路由；备用入口页的 Origin 被改写为 CDN 页面的 Origin，使游戏服务器的白名单不必改动）。
  Pages 的 `_headers` 也允许跨源读取（`Access-Control-Allow-Origin: *`），镜像页面可以反过来回退到 CDN。
- **配置**：`XLQY_WEB_MIRROR_BASES`、`XLQY_WEB_FALLBACK_ENTRY`（写进页面）、`XLQY_WEB_MIRRORS`（每台镜像一项 `<ssh 主机>=<网址>`，发版时逐台更新）、`XLQY_WEB_MIRROR_ROOT`（发布位置），
  都在私有 `deploy.env`（示例见 `ops/deploy.env.example`）；不设置时页面没有镜像，行为与以前相同（只是多了期限、重试与续传）。
- **测试**：`node --test client/web/loading.test.mjs`（期限、停顿续传、200 重来、错误起点丢弃、换源、优先源、页面内重试、备用入口、胶水导入换源与缓存规避）、
  `stream/origins_tests.rs`、`tools/web_assets/test_web_deploy_tree.py`；浏览器有损线路检查 `client/test/lossy-loader-cdp.mjs`
  （同一棵树由两个 serve-lib 端口提供，限速 + 主源分片 1/3 连接重置、1/3 只给一半正文、胶水首个请求重置、每 5 个资源请求重置 1 个，
  必须不显示失败界面就到达首帧，并且用过镜像）。

### 3.8 导入资源包（2026-12-14）

默认仍是按需加载。电脑浏览器的玩家可以选一个**资源包文件**（`.xwrp`，约 1 GB，含部署树里的全部分片、包和单文件），
存进浏览器后游戏从本机读，以后每次打开都直接用。不用 PWA / Service Worker，文件只在本机读，不上传。

- **入口**：加载页和登录页右上角「导入资源包」；进游戏后在「系统设置」底部「资源包」。手机、平板浏览器和 Electron 不显示
  （`asset-store=off` 时也不显示）。面板、文件格式和存储都在 `client/web/asset_pack.js`（中英文字自带）。
- **打包**：`python3 tools/web_assets/resource_pack.py build --tree <部署树> --out <文件>.xwrp --label <版本>`，写完会读回来和
  部署树逐字节比对。包里是原版美术，**不进公开仓库，也不挂到公开仓库的 Release**。
- **格式**（小端，非 JSON）：`"XLQYWRP1" | 版本 u32 | 目录长度 u32 | 目录 SHA-256`，目录列出块（长度、SHA-256）和文件
  （块号、偏移、大小、`assets/` 下的路径），后面是各块。块按路径摘要切分，改一个文件通常只换一个块。
- **存储**：IndexedDB `xlqy-asset-pack`，每块一个 Blob，键是它的 SHA-256。已有的块不重写，所以中断后再选同一个文件会接着导入，
  换新包只写变化的块；所有块到齐才切换目录，失败或取消时旧包照用。导入时请求 `navigator.storage.persist()`。
- **读取顺序**：内存 → IndexedDB 缓存 → 资源包 → 网络（`package_source/{asset_pack,packed}.rs`）。资源包里的内容按当前内容索引核对
  （分片、包成员、单文件都有校验值），不符就当没有，改从网络取。所以更新后旧资源包仍然能用，只下载变化的部分；改过的资源包影响不了游戏。
  从资源包读到的文件不再写进 IndexedDB 缓存。
- **仍走网络**：页面、WASM、内容索引、直接由 `<audio>` 播放的短音效。
- 渲染报告 `asset_stream` 新增 `imported_files`、`imported_bytes`、`imported_stale`（与当前版本不符而改走网络的次数）。
- 测试：`node --test client/web/asset_pack.test.mjs`、`tools/web_assets/test_resource_pack.py`、
  浏览器 E2E `client/test/asset-pack-cdp.mjs`（真实 Chromium 里选文件导入、刷新后从本地读、改坏的包不影响画面）。

### 3.9 高清图片（2026-12-22）

「系统设置 → 界面图片」的高清一套放在 `assets/hd/`，路径与原图相同，格式是 WebP（`hd/ui/x.webp` 对应 `ui/x.png`）。
原图保持 PNG。高清图的 PNG 母版不进资源包。高清一套只用新画的图：有新图的地方都不回退到原图。

0. 颜色：放大模型把半透明的图当成黑底处理，特效、火焰、水面、光效会偏暗。`tools/restore_colours.py` 按原图把整体颜色校回来，新画的细节和轮廓不变；同一段动画的各帧一起校。先做这一步，后面几步都用校好的 PNG。
1. 界面、图标、头像、地图：用 `cwebp -q 82 -sharp_yuv -m 4` 转成 WebP（约为 PNG 的八分之一），`tools/art_sets.py` 放进 `hd/`。
2. 技能特效：按完整尺寸使用，不缩小（所有者决定，2026-12-23）。`tools/effect_memory.py` 量出每个特效占的内存，写进 `effects.json`。
3. 怪物、NPC、宠物、召唤物的动作图：`tools/cut_actor_sheets.py` 裁掉每格四周的空白；太大的按方向拆成 8 个文件。
4. 人物和坐骑由多层图片拼成：`tools/enlarge_layers.py` 把各层统一成同一倍数（人物 2 倍，坐骑 1.25 倍），每格单独缩放。

`build_support/enlarged_art.rs` 在编译客户端时核对高清图与原图的形状（取整误差最多 1 像素），并把清单编进客户端。
网页端由浏览器自己解码 WebP，WASM 里没有备用解码器；桌面原生版用 `image`。

### 3.10 世界图片的显存（2026-12-23）

WebP 文件小，但解码后每像素 4 字节。世界里的高清图（特效、地砖、场景物件、怪物、NPC、宠物、点击标记）另存一份显卡直接读的 BC7 块，
每像素 1 字节，不解码、不重新编码就上传：

- **`tools/block_pictures.py`** 从 `hd/` 生成 `bc/`：每一帧单独裁到画了东西的部分（按 4×4 像素取整），压成 BC7，再用 zstd 打包成 `.xbp`
  （格式见 `client/src/platform/package_assets/blocks`）。比图片新的文件不重做。
- **只有完整尺寸**：高清图始终按 `hd/` 的完整尺寸加载，没有缩小的副本（所有者决定，2026-12-23）。
- **选择**：`runtime_config/art_set.rs`。世界里的图有 BC7 块就用块。显卡不支持 BC7（wgpu 的 `TEXTURE_COMPRESSION_BC`）时，
  `frame_image_loader.rs` 在加载时把块解成像素，画面一样，显存回到每像素 4 字节。界面窗口、小地图和人物、坐骑仍用 WebP。
  例外是创建角色的人物动画（`screen_ui/block_textures.rs`）：每张都是整屏大小，按预乘颜色存，不裁边。
- **按字节计的上限**：地图预载 256 MiB（`map/prefetch/plan.rs`，仍不超过 512 张），附近的人和怪 192 MiB（`remote_prefetch/budget.rs`），
  特效按 `effects.json` 里的大小。
- **地图边走边加载**：只准备画面四周 256 px，走动时再多准备前进方向的 512 px（`map/prefetch/heading.rs`）；身后的由
  `image_cache` 释放。改动前是四周各 768 px，约三分之二用不到（最密的巫山：736 张 → 252 张）。

杭州城同一位置、1280×800、隐藏的 Chrome、进城 48 秒后：

| | 贴图 | 显卡进程 | WASM 内存 | 进城下载 |
| --- | ---: | ---: | ---: | ---: |
| 原版 | 111 MB | 258 MB | 631 MB | 9 MB |
| 高清，2026-12-22 | 739 MB | 908 MB | 344 MB | 未单独测 |
| 高清，BC7，四周各 768 px | 260 MB | 428 MB | 317 MB | 106 MB |
| 高清，BC7，边走边加载 | 208 MB | 373 MB | 297 MB | 77 MB |

不支持 BC7 的显卡在 2026-12-22 的地图范围下约 609 MB（当时读 WebP；解开的块同样大）。

代价是文件：`hd/` 3.0 GB，`bc/` 5.6 GB（原图 1.1 GB）。
网页版不带已经有块的 WebP（`tools/release_art.py`，2026-12-25）：少 23,246 个文件、1.57 GB，剩 7.94 GB。
桌面安装包反过来，只带 WebP，块在安装时生成（2026-12-26，[pictures-made-on-install.md](design/pictures-made-on-install.md)）：素材 4.62 GB。
窗口画的图仍要带 WebP。`hd/skills/` 里除了 `ui_*`，还有 166 个技能图标 `*_icon`：3.0.0 漏了它们，选「高清」时技能图标全是空的（2026-12-25 修正，约 1.1 MB）。
高清图取不到时，客户端改用原图（`screen_ui/image_locale.rs`），到换图片或重新进游戏时才再试一次。
两套都放进网页部署共 27,620 个文件，超过 Cloudflare Pages 免费版的 20,000（§5），上线前要先减少或分开部署。

## 4. 改动后

同一场景、同一冷启动条件（HTTP 缓存关闭、IndexedDB 清空）：

| 场景 | 请求（前 → 后） | 资源字节（前 → 后） | 重复下载（前 → 后） |
| --- | ---: | ---: | ---: |
| startup | 57 → 59 | 2.96 → 2.98 MiB（+16 KB 内容索引） | 0 → 0 |
| login | 4 → 4 | 0.17 → 0.17 MiB | 0 → 0 |
| enter_city | 520 → 383 | **23.07 → 11.36 MiB**（角色图集 13.66 → 1.86） | 138 → 0 |
| relog_portal（新页面） | 641 → 130 | **27.49 → 4.34 MiB**（大部分来自 IndexedDB；天目山 `.fbs`+`.jpg` 已在此处预取） | 258 → 0 |
| map_change | 247 → 54 | **22.79 → 2.26 MiB**；地图帧请求 2 → 0（已预取） | 191 → 0 |
| warm_reload（老玩家刷新） | 626 → 63 | **32.60 → 2.98 MiB**（其余 300+ 文件来自存储） | 259 → 0 |

- **登录 + 进入杭州城：11.53 MiB，占全集 938.2 MiB 的 1.23%**（之前 23.24 MiB / 2.48%）；
  加上 startup 的资源部分共 14.5 MiB（1.5%）。WASM 本身另计 35 MiB 原始（gzip 约 11 MiB，CDN 会压缩）。
- **换图只加载目标图的资源**：map_change 中的瓦片只属于 `tiles/天目山`，其余是天目山可见的场景物件与怪物图集；
  地图帧与小地图已在走向传送点时预取。
- 渲染：四个场景的渲染报告都满足 `map.ready`、主角精灵已画、`actor_sprites.failed == 0`；
  浏览器内统计 `asset_stream.local_share` 在 relog/map_change/warm 中为 0.84–0.92（请求由内存、合并或存储回答）。
- 旧 E2E `ambassador_dialogue_pwright_e2e`（对话 UI、头像、通天塔换图）在新包 + 无 JSON 源上通过。

E2E 阈值（`--assert`，基线全部不满足，改动后全部满足）：登录 + 进城 ≤ 全集 2%；换图 ≤ 6 MiB 且 ≤ 200 请求、
只含目的地瓦片、无地图帧请求；刷新 ≤ 4 MiB 且有存储命中；任何阶段零重复下载、零 JSON 请求、零失败。

## 5. 托管：Cloudflare Pages Free 网页版（已实现，2026-11-19；尚未上线）

Cloudflare Pages Free：每次部署 ≤ 20,000 个文件、单文件 ≤ 25 MiB，**不支持 Range 请求**
（见 `installer-launcher-design.md` §2）。可服务文件 30,735 个（超限）；WASM 36.8 MB（超单文件上限）。

做法：**按客户端的请求单位打包**（每包整体取回，粒度与“同时会用到”的文件一致；规则在 `export_web_assets.py` 的 `pack_unit`）：

| 资源 | 方式 | 结果 |
| --- | --- | --- |
| 角色图集 enemies/npcs/pets/mounts/summons/player、地图 `.fbs/.jpg`、音频（`<audio>` 按 URL 取）、≥ 512 KiB 的文件 | 单文件，原路径 | 共 6,234 个单文件（含下两行的零散文件） |
| 地图瓦片 `tiles/<地图>` | 瓦片编号每 16 个一包（编号是瓦片种类，同一张图的视口会用到其中大部分） | 119 包 |
| 场景物件、技能特效、UI 图片 | 每个“帧集合”（同名去掉 `_fNNN` / `_icon`）一包：一张图的动画帧一起用，同目录的其它变体通常不用 | — |
| 单帧的小图（< 64 KiB：图标、UI 小件） | 同目录内合成 ≤ 256 KiB 的包 | — |
| 任何超过 4 MiB 的单位 | 按 ~2 MiB 切开 | — |
| 合计 | 880 包 + 6,234 单文件 + 313 分片 + 根索引 = 7,428 个资源文件；页面 / JS / 3 个 WASM 分片 / 退役 Service Worker / `_headers` 另 8 个 | **共 7,436 个文件、1.02 GB；最大 16 MiB（WASM 分片）；最大包 3.98 MB；包中位 105 KB、P90 0.36 MB** |

（最初按“每个物件目录一包”时：进杭州城下载 23.4 MiB、登录界面因 3.2 MB 的英雄立绘包涨到 3.1 MiB，超过 2% 阈值，所以改成帧集合。）

- 包名包含目录和成员名（见 §3.2），一个包 URL 只对应一组文件，不会因为重复图片被取两次。
  内容不变的包名字不变：Wrangler 按内容哈希跳过已上传的文件，以后发版只上传变化的包、分片、页面和索引。
- **WASM 分片**：`web_deploy_tree.py finish` 把 `_bg.wasm` 切成 `<stem>.part<N>-<hash>.wasm`（每片 ≤ 16 MiB，仍是 `application/wasm`，
  Cloudflare 照样压缩），页面先并行取回所有分片、核对总长度再交给 `init`；预加载也改成这几个分片。
- **图标**：`build_web_client.sh` 把 `app-icon/out/web/`（不进仓库，见 `tools/app_icon/README.md`）的标签页图标和手机桌面图标交给
  `finish --app-icon`，写进页面；缺文件就停，开发构建用 `--no-app-icon`。离线单文件网页把两个小图标直接写在页面里。
- **按内容命名的索引**：example.com zone 的 Browser Cache TTL 会把 `.bin`/`.js` 的 `Cache-Control` 改写成
  `max-age=14400`（不管 `_headers` 写什么；zone 设置不动），只有页面本身可靠地 `no-cache`。所以 `finish` 把索引另存为
  `assets/content-index-<blake2b-64>.bin` 并写进页面 `<meta name="xlqy-content-index">`；客户端读页面点名的那一份，
  meta 形状不对就当作没有索引（fail closed，不回退到可能过期的固定文件）。固定的 `assets/content-index.bin` 保留给
  Electron 壳（Node `fetch` 没有 HTTP 缓存）和旧页面。旧 worker 的 `/service-worker.js` 路径无法改名，也不需要：它注册时没有
  `updateViaCache`，浏览器每次更新检查都以 `no-cache` 取主脚本。
- **`_headers`**：WASM 分片、JS 胶水、`/snippets/*`、`/assets/packs/*`、`/assets/index/*`、`/assets/content-index-*` 为
  `public, max-age=31536000, immutable`；`/`、`/index.html`、`/assets/content-index.bin`、`/service-worker.js` 为 `no-cache`
  （后两个会被 zone 改写，见上）；
  其它单文件不设规则（Pages 会把多条匹配规则的值拼起来，所以不写 `/assets/*` 总规则；默认就是 `max-age=0, must-revalidate`，
  持久化靠 IndexedDB）。全站 `nosniff`；任何地方都不出现 JSON 内容类型。页面与资源同源，不需要 CORS。
- **端点**：页面写入 `xlqy-ws-url=wss://game.example.com/ws`、`xlqy-server-http-base=https://game.example.com`；
  资源基址仍由页面脚本取自身来源（同源）。
- **旧版本 Service Worker**：历史 play.example.com 在 `/service-worker.js` 注册过拦截 `/assets/` 的 worker；
  新部署在同一路径放退役脚本（清 Cache Storage、注销、刷新页面，无 fetch 处理），页面若仍被旧 worker 控制也会注销并刷新一次。
- **校验**：`web_deploy_tree.py verify`（构建结束、部署前本机、rsync 后 build-host 各一次）检查文件数、单文件大小、
  无 `.json/.map`、JS/HTML 中无 `JSON.parse(`/`application/json`、WASM 分片齐全、索引为 v2、页面连的是生产 WebSocket；
  另跑 `web-companion/scripts/no-json-gate.mjs`。部署见 `docs/deployment.md` §4（`tools/web_assets/deploy_web_client.sh`）。

### 5.1 本地验证（serve-lib 单一来源，2026-11-19）

部署目录挂在 serve-lib 的 `/`（`http://dev.example.com:9497/`，绑定 Tailscale IP），
跑 §1 同一个按需 E2E（HTTP 缓存关闭；开始前清空该来源的 IndexedDB = 全新状态）。对照组是同一页面 + v1 一文件一 URL 导出（端口 9498）。
zh、en、v1 都 `--assert` 通过（各有一次因与并行 E2E 抢前台导致的超时，重试通过）：

| 场景 | v1 未打包（zh）请求 / 资源字节 | v2 打包（zh） | v2 打包（en） |
| --- | ---: | ---: | ---: |
| startup | 55 / 2.98 MiB | 16 / 2.99 MiB（6 包、5 分片） | 16 / 2.99 MiB |
| login | 4 / 0.17 MiB | 5 / 0.31 MiB | 7 / 0.41 MiB |
| enter_city | 383 / 11.29 MiB | **166 / 15.77 MiB**（73 包、36 分片） | 168 / 15.81 MiB |
| relog_portal（新页面） | 138 / 4.34 MiB | 53 / 3.44 MiB | 53 / 3.37 MiB |
| map_change（杭州城→天目山） | 55 / 2.26 MiB | 31 / 4.03 MiB（10 包） | 31 / 4.03 MiB |
| warm_reload（刷新） | 101 / 3.29 MiB | **21 / 2.77 MiB**，IndexedDB 命中 308，`local_share` 0.99，0 次分片请求 | 19 / 2.44 MiB，命中 334 |

（请求数含页面与 WASM；WASM 本身三阶段各 35.3 MiB 未计入资源字节。）

- 登录 + 进城：v2 16.1 MiB = 全集 1.71%（en 1.73%），v1 1.22%；阈值 2%。打包用多下 ~4.5 MiB 换来请求数减半以上。
- 换图 4.03 MiB / 31 请求（阈值 6 MiB / 200），只含天目山瓦片；地图帧已在传送点旁预取。
- 刷新时分片、文件都从 IndexedDB 来；网络只剩音乐（不进存储的部分）和少量新进视口的包。
- 全程零重复下载、零 JSON 请求、零失败请求；四个场景都渲染完成（`map.ready`、主角精灵、`actor_sprites.failed == 0`）。

## 6. 遗留 / 后续

- WASM 体积（35 MiB 原始）是冷启动的大头：可把 `cjk.ttf`（4 MB）、点阵字体（1.8 MB）和类型化注册表移到按需的 FBS 资源，
  并在 CDN 上用 brotli；本次未改。
- 音效（`.wav`）仍由 `<audio>` 直接从 HTTP 源流式取，不进 IndexedDB（每个几 KB–几十 KB）。
- 打包（§5）已实现但**尚未部署**到 play.example.com（等用户确认；首次部署会替换线上历史版本）。
  不加 `--pack` 的导出仍是 v1 一文件一 URL，serve-lib / Electron 远端模式照用。
- 打包源的 Electron 远端模式只有单元测试（v2 根索引、包按内容名缓存），未实跑。
- 进城比未打包多下约 4.5 MiB（整包取回的代价）；若要更省，可把瓦片按实际视口共现统计分组，或对大场景物件包再细分。
- serve-lib 没有缓存头配置；持久化完全依赖 IndexedDB / Electron 磁盘缓存，不依赖 HTTP 缓存。
- Electron 远端模式：单元测试覆盖缓存、合并、重试、JSON 拒绝、目录失效；另在开发模式外壳上实跑
  （离线模式 + `XLQY_ASSET_ORIGIN` 指向 serve-lib 导出源，隐藏窗口自动登录）：进入杭州城并加载 4701 地面 + 4794 场景物件，
  磁盘缓存只有 816 个文件 / 19.8 MiB（本地全量内容约 1 GB），退出时服务端正常存档。尚未在打包后的 `.app` 上验证。
- `client/tests/runtime_json_ratchet.rs` 在基线 85e9eff78 上就失败（`crates/core/src/i18n/mod.rs` 的文档注释含 `.json`，
  不在白名单里）；本次改动没有新增任何 JSON 使用。

## 7. 如何复现

```sh
# 1. 导出无 JSON 的静态源（硬链接，约 20 s）
python3 tools/web_assets/export_web_assets.py --assets assets --out <dir>
# 2. Web 包
(cd client && env -u NO_COLOR CARGO_INCREMENTAL=0 trunk build --release --dist <web>)
# 3. serve-lib 同端口提供两者（绑定 Tailscale IP），并用 curl -I 验证
serve-lib register <web> --route /xlqy-bevy-native --port <p> --bind $TAILSCALE_IP
serve-lib register <dir>/assets --route /assets --port <p> --bind $TAILSCALE_IP
# 4. E2E（tools/e2e/headless-chrome.sh start 之后）；XLQY_ASSET_E2E_MEASURE_ONLY=1 只测量不断言
XLQY_REVIEW_URL=http://$TAILSCALE_HOST:<p>/xlqy-bevy-native XLQY_STATIC_ASSET_BASE=http://$TAILSCALE_HOST:<p> \
XLQY_E2E_BIND_IP=$TAILSCALE_IP XLQY_E2E_PUBLIC_HOST=$TAILSCALE_HOST \
cargo test --release -p xlqy3-server --features test-world-harness --test on_demand_assets_pwright_e2e -- --ignored
```

打包源（Pages 布局，单一来源）：

```sh
sh tools/web_assets/build_web_client.sh --out <dir>          # 报告在 <dir>.pack-report.json（测试用 JSON，不在部署目录里）
serve-lib register <dir> --route / --port <p> --bind $TAILSCALE_IP --timeout 6h
XLQY_REVIEW_URL=http://$TAILSCALE_HOST:<p> XLQY_STATIC_ASSET_BASE=http://$TAILSCALE_HOST:<p> \
XLQY_ASSET_PACK_REPORT=<dir>.pack-report.json XLQY_ASSET_E2E_LOCALE=zh|en \
XLQY_E2E_BIND_IP=$TAILSCALE_IP XLQY_E2E_PUBLIC_HOST=$TAILSCALE_HOST \
cargo test --release -p xlqy3-server --features test-world-harness --test on_demand_assets_pwright_e2e -- --ignored
```

`XLQY_ASSET_PACK_REPORT` 让报告把包请求算到所属目录（瓦片属于哪张图等）；每阶段另有 `pack_requests` / `shard_requests`。

`XLQY_ASSET_E2E_LOCALE=en` 跑英文会话（默认 `zh`；页面 URL 固定 `locale=`，结果不依赖浏览器语言）。英文会话额外断言：
声明的英文变体（`assets/ui/i18n/en/`）只在其界面出现时请求（登录面板在 startup、角色列表与门派徽章在 login、聊天框在 enter_city），
对应的中文原图一张都不下载；中文会话不请求任何变体。

报告：`artifacts/pwright/on-demand-assets/latest/report.json`（每阶段请求/字节/分类/最大文件/重复下载/渲染报告）
与同目录 `network.jsonl`（原始 CDP 事件）。
