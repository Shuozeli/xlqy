# 一套代码，网页版和原生版：客户端平台层设计

状态：设计（2026-12-17）。没有写代码。按约定，框架类的工作先停在设计阶段，等决定实施再动手。

起因：网页版要继续维护，桌面端又要做原生版（试用版见 [native-desktop.md](native-desktop.md)，前期测量见 [../native-desktop-client-experiment.md](../native-desktop-client-experiment.md)）。两边如果各写一份，会越走越远；如果有一层清楚的平台接口，以后还能把它做成“同时写原生和网页”的框架。

本文的数字都是在分支 `feat/native-desktop`（a424afa）上量的。`main` 在往前走，落地时每个数字要重新量。

## 一句话

规则只有三条：

1. **一个线程拥有全部游戏和画面状态**，网页和原生都一样。别的线程只做“拿走一份数据、交回一份数据”的活，结果放进队列，在每帧固定的一个点取。
2. **平台相关的代码只在 `client/src/platform/web` 和 `client/src/platform/native` 里**。别处不写 `cfg(target_arch = "wasm32")`。
3. **两边之间是一份明确的接口**：一组服务，每个服务是“请求消息 + 回复消息”，网页、原生、测试各实现一份。

---

## 1. 现在的样子（实测）

### 1.1 代码量

只数非测试代码（去掉 `tests.rs`、`*_tests.rs`、`tests/`）：

| 部分 | 位置 | 行数 | 说明 |
|---|---|---|---|
| 纯游戏核心 | `client/crates/core` | 31,076 | 没有任何依赖（`crates/core/Cargo.toml` 的 `[dependencies]` 是空的） |
| 线路协议 | `client/crates/wire` | 11,840 | FlatBuffers 编解码，`apply_s2c_to_world`，`session_link` |
| 走路 | `client/crates/movement` | 2,229 | 只依赖 core 和 glam |
| 会话流程 | `client/crates/app` | 2,723 | 依赖 core 和 realmkit 的 `engine-client` |
| Bevy 画面和界面（整个 `xlqy-bevy`） | `client/src` | 83,042 | 含下面两行 |
| 　网页平台 | `client/src/platform/web` | 4,899 | WebSocket、fetch、IndexedDB、资源包 |
| 　原生平台 | `client/src/platform/native` | 6,284 | tungstenite、本地文件、rodio、rfd |
| 桌面外壳 | `client/crates/desktop-shell` | 1,912 | 不依赖 Bevy（只有 `url`、`sys-locale`） |
| 手机（Godot） | `client/crates/godot-client` | 23,421 | 用 core、wire、movement，**不用 Bevy**（`bevy` 名字指向 `bevy-shim`，只有 glam） |
| 文字网页版 | `client/crates/web-facade` | 10,508 | 无 IO 的会话驱动 + wasm-bindgen 接口 |

注意 `client/src/platform/` 下面另有八个目录不是平台代码，而是共用代码：`package_assets`、`path_correlation`、`ranking`、`shop_windows`、`assistant_window`、`assistant_messages`、`engine_plugins`、`repeat_run_probe` 等（`main.rs` 用 `#[path]` 挂进来）。真正分平台的只有 `web` 和 `native` 两个。

### 1.2 其实已经有一份接口，只是没写下来

`main.rs:82-106` 按目标把 `platform/web/mod.rs` 或 `platform/native/mod.rs` 挂成同一个模块名 `net`。两个文件各自提供同名函数（`connect`、`disconnect`、`send_bytes`、`try_send_bytes`、`conn_display`、`close_if_stalled`、`fetch_path`、`remembered_account`……）。`client/src` 里有 33 个平台目录以外的文件调用 `net::`，用到约 50 个名字。

这就是今天的平台接口。问题是：

- 没有类型，靠两边函数名碰巧一致。少一个函数，只有在编那个目标时才知道。
- 没有测试替身。测试只能接真的网页或真的原生。
- 很多平台差别没走 `net`，而是直接在业务代码里写 `cfg`（下一节）。

### 1.3 平台目录以外的 `cfg`

数法：`client/src` 里匹配 `target_arch = "wasm32"`、`feature = "godot_host"`、`cfg(unix)`、`cfg(windows)`、`target_os =` 的地方，不在 `platform/web`、`platform/native` 下。

| 范围 | 文件 | 行 |
|---|---|---|
| `client/src/platform/` 以外 | 43（41 个 wasm32，2 个 `godot_host`） | 178 |
| `client/src/platform/` 里的共用目录 | 27 | 74 |
| 合计（棘轮的起点） | **70** | **252** |

`crates/web-facade` 另有 17 个文件，几乎都是 `cfg_attr(target_arch = "wasm32", wasm_bindgen)`：那个 crate 本身就是文字网页版的绑定层，不算在内。

下表是平台目录以外的 41 个 wasm32 文件，逐个写明它真正要的平台服务和该去哪。“服务”一列对应第 3 节。

| 文件 | `cfg` 在管什么 | 要的服务 | 去处 |
|---|---|---|---|
| `main.rs` | 挂 `net`；`play_sound` 两份；原生的启动检查、截图探针、退出时 `desktop_shell::finish` | 平台装配、声音 | `platform::Plugin` 一行装上；`play_sound` 并入声音服务 |
| `action_observation/mod.rs` | 浏览器测试接口 `window.xlqy_*` 记录动作 | 测试观测 | `platform/web/debug`；模型留共用、去掉 cfg |
| `action_observation/projection.rs` | 同上的 JSON 视图 | 测试观测 | 同上 |
| `assistant/config_file/mod.rs` | 文件选择框的 `accept` 字符串 | 文件对话框 | 作为请求参数，去掉 cfg |
| `assistant/config_import/mod.rs` | 原生上未用，`allow(dead_code)` | 文件对话框 | 两边走同一个导入，去掉 cfg |
| `assistant/status.rs` | 只给网页调试导出用，`allow(dead_code)` | 测试观测 | 序列化部分进 `platform/web/debug` |
| `clock.rs` | `ClockCommand` 只由页面调试时钟发 | 测试观测 | 原生脚本也用，去掉 cfg |
| `game_render/frame_wants/mod.rs` | 告诉网页资源队列哪些图想要 | 资源 | 资源服务的“想要”消息；原生可以忽略 |
| `game_render/map/change_timeline.rs` | `performance.now()` 对 `Instant`；调试 JSON | 时钟、测试观测 | 时钟服务 |
| `game_render/vfx/sound.rs` | `HtmlAudioElement` 对 rodio | 声音 | 声音服务 |
| `music/player.rs` | 同上，音乐 | 声音 | 声音服务 |
| `resource_presentation/model.rs` | 原生收包没用全，`allow(dead_code)` | 收包 | 合并收包后自然消失 |
| `runtime/asset_loading.rs` | 加载进度只在网页发布 | 资源 | 资源服务的进度资源 |
| `runtime/crash_report/mod.rs` | panic 钩子、`xlqyReport` 桥 | 错误报告 | 错误报告服务 |
| `runtime/frame_cap.rs` | 帧率上限：页面 `frame_driver.js` 对 `window_state` | 窗口生命周期 | 窗口服务 |
| `runtime/game_window.rs` | 原生改窗口描述（图标、标题） | 窗口、桌面外壳 | 窗口服务 |
| `runtime/inbox/connection.rs` | 网页的连接状态 `CONN` | 连接 | 连接服务的状态 |
| `runtime/inbox/debug_exports.rs` | 渲染报告、快照，给浏览器测试 | 测试观测 | `platform/web/debug` 或观测服务 |
| `runtime/inbox/npc_death.rs` | `record_combat_event` 只给网页收包 | 收包 | 合并收包 |
| `runtime/inbox/pending_action.rs` | 原生没用全，`allow(dead_code)` | 收包 | 合并收包 |
| `runtime/inbox/queues.rs` | `PREVIEW` 只给网页 | 测试观测 | 观测服务 |
| `runtime/latency/mod.rs` | 隐藏标签页时在收心跳处补发 ping | 连接、窗口 | 合并收包后两边都调用（原生无害） |
| `runtime/locale_pref.rs` | localStorage 对外壳文件；`navigator.language` 对系统语言 | 小存储、启动配置 | 小存储服务 |
| `runtime/options_pref.rs` | localStorage 对 `options.ini` | 小存储 | 小存储服务 |
| `runtime/reconnect/mod.rs` | `console.log` 对 `eprintln!` | 无 | 改用 `bevy::log`，两边都能用 |
| `runtime/reconnect/stored_login.rs` | 记住登录：localStorage 对文件；`file:` 页面不记；吊销令牌走单独连接 | 小存储、连接 | 小存储 + 连接的“发一帧” |
| `runtime/resource_probe/mod.rs` | 浏览器钩子 | 测试观测 | 观测服务 |
| `runtime/screen_mode.rs` | 全屏：页面监听对 winit | 窗口 | 窗口服务 |
| `runtime/window_idle/mod.rs` | 最小化：`frame_driver.js` 对 winit | 窗口 | 窗口服务 |
| `runtime_config.rs` | 从页面 URL 和 `<meta>` 得到服务器地址 | 启动配置 | `platform/web/config` |
| `runtime_config/asset_urls.rs` | ws 地址、静态资源根、镜像、媒体 URL | 启动配置、资源 | 启动配置 + 资源的虚拟路径 |
| `runtime_config/owned_reader.rs` | 只网页用，`allow(dead_code)` | 资源 | `platform/web/package_source` |
| `runtime_config/page_flags.rs` | URL 参数对环境变量（缩放、调试、资源开关） | 启动配置 | 启动配置的开关表 |
| `runtime_config/platform/mod.rs` | 浏览器、Electron、本地内容的判断 | 启动配置 | `platform/web` |
| `runtime_config/play_mode/mod.rs` | 联网/单机：页面参数对外壳 | 桌面外壳 | 外壳服务 |
| `runtime_config/world_compositing.rs` | WebGL2 浮点渲染目标探测 | 渲染能力 | 平台插件在启动时给出能力表 |
| `screen_ui/hud/minimap/mod.rs` | 预热只在网页用 | 资源 | 资源服务的预取 |
| `screen_ui/hud/server_label/local_time.rs` | `js_sys::Date` 对 `localtime_r` / Windows | 时钟（时区） | 时钟服务 |
| `screen_ui/ime/mod.rs` | 浏览器文字代理 | 输入法 | 输入法服务 |
| `screen_ui/mod.rs` | WebGL2 关掉 egui 的 bindless | 渲染能力 | 平台插件设置 `EguiPlugin` |
| `screen_ui/system/mod.rs` | 资源包导入只网页有 | 资源 | 资源服务的能力标志 |

另外两个：`game_render/map/object_clock.rs`、`movement_sync/peer_manual_path/mod.rs` 只为 `godot_host` 关 `dead_code` 警告。

共用目录里的 27 个文件，按目录归类：

| 目录 | 文件 | 在管什么 | 去处 |
|---|---|---|---|
| `platform/package_assets` | 23 | XSF、XSM、XSB 读取器和逐帧预算只在网页编；`godot_host` 也开一部分 | 读取器去掉 cfg（原生也要读，见 [native-desktop.md](native-desktop.md) 差距表）；预算是网页执行器的事 |
| `platform/assistant_window` | 2 | 文件选择 | 文件对话框服务 |
| `platform/engine_plugins` | 1 | 日志过滤、GPU 内存块大小 | 平台插件 |
| `platform/ranking` | 1 | 原生没接全，`allow(dead_code)` | 合并收包 |

按服务统计（41 个文件，一个文件可以要几个服务）：测试观测 8、资源 6、启动配置 5、窗口 5、收包 3、连接 3、小存储 3、声音 3，时钟、文件对话框、渲染能力、桌面外壳各 2，其余各 1。**最多的一类是测试观测**，不是功能。

### 1.4 收包代码：两份，已经走样

服务器发来的每一帧都要解码，然后改世界、推队列、弹窗口。这件事现在写了两份：

| | 网页 | 原生 |
|---|---|---|
| 位置 | `platform/web/mod.rs` 的 `dispatch_s2c`（237–868 行），加 `equipment_upgrade.rs` 53 行 | `platform/native/inbound/` 8 个文件，非测试 667 行 |
| 连接部分 | `link.rs`、`socket_link.rs`、`socket_send.rs`，约 240 行 | `connection.rs`、`framing.rs`、`mod.rs` 的连接函数，约 450 行 |

手机端（`crates/godot-client/src/inbound/`）是第三份；文字网页版（`crates/web-facade/src/client/receive.rs`）是第四份，但它是无 IO 的驱动，写法正是本文想要的样子。

逐项对比两份（所有项都核对过代码）：

| 差别 | 网页 | 原生 | 建议 |
|---|---|---|---|
| **在哪个线程分派** | 页面主线程，WebSocket 的 `onmessage` 回调里，总在两帧之间 | **连接线程**（`connection.rs:365` 调 `inbound::dispatch_s2c`），可能落在一帧的两个系统之间 | 回到游戏线程（第 2 节） |
| 单帧大小上限 | 16 MiB（`socket_link.rs` `MAX_FRAME_BODY`） | 4 MiB（`framing.rs`，和服务端一致） | 属于连接层，第 3 步不动；之后单独一步把网页改成 4 MiB |
| 登录时的目录哈希 | 先准备目录资源，再带哈希登录（`catalogue_asset::prepare_then`） | 哈希填 0，服务器在连接里发整份目录（`connection.rs` `run_socket`） | 属于资源服务：原生有本地目录时也带哈希 |
| 没有请求号的 `MapResource`、`PathResponse` | 放进 `MAP_INBOX`、`PATH_INBOX` | 丢掉（注释：不请自来的帧不能换掉场景） | 第 3 步先用网页的做法；确认网页不再依赖后，单独一步两边都丢掉 |
| 自动测试角色的 `LoginOk` | 门派读 URL 的 `profession`，默认 2 | 固定 2（`session.rs` `enter_with`） | 门派进启动配置 |
| `Heartbeat` | `latency::heartbeat_received`（顺带补发 ping）并把状态设为在线 | 只推 `SERVER_TIME_INBOX` | 用网页的 |
| 在线状态 | 收到 World、Heartbeat 时设为在线 | 从“socket 已开 + 已进世界”推出来（`mod.rs` `conn_display`） | 连接服务给事件，状态由共用代码推 |
| `ActorMotionStopped` | 增加 `FBS_WORLD_REVISION` | 不增加 | 用网页的 |
| 哪些帧会让界面重建 | 白名单，约 36 种 | 黑名单，除 `NpcUpdate`、`EntityMovement`、`PlayerJump` 都算（`world.rs` `shows_on_screen`）；所以 `MapPkMode` 只在原生上重建界面 | 用网页的白名单，写成 wire 里的一个函数 |
| 欧冶子、日常、自动选择、四种装备刷新 | 只在那一大组世界事件之后（`equipment_upgrade::send_refresh`） | 每次 `world::apply` 之后，包括商店、进地图、移动计划 | 用网页的 |
| 战斗记录 | `record_combat_event`，对那一大组事件 | `record_npc_death` 每次 apply，`record_combat_outcome` 只对 ActionResult | 结果相同，统一成一个 |
| 测试观测 | `action_observation::record_transport` 等三处 | 没有 | 观测服务，两边都记 |
| 日志 | `clog`，受 `WIRE_LOG` 控制 | 几处 `eprintln!` | 统一用 `bevy::log` |

结论：两份的骨架相同，都用 `xlqy_wire::apply_s2c_to_world` 和 `session_link`；差别都在边上，而且多半是有一边漏改。试用版的“商店和摆摊窗口在原生上打不开”就是这样来的。合并时**以网页为准**（它是线上跑的那份），每条差别补一个测试。

### 1.5 线程（现状）

先说结论：网页天生单线程；原生大部分也是单线程，但收包不是。

**Bevy 本身**（`cargo tree -e features` 核对）：

- `bevy_ecs` 的 `multi_threaded` 特性在两个目标上都没开。按 `bevy_ecs-0.19.1/src/schedule/executor/mod.rs` 的 `default_executor`，系统都用 `SingleThreadedExecutor`，**所有系统在主线程上跑**。
- `bevy_render`、`bevy_internal` 的 `multi_threaded` 也没开，所以没有“流水线渲染”线程（`PipelinedRenderingPlugin` 只在那个特性下才加）。
- `bevy_tasks` 的 `multi_threaded` 只在原生上开，是 `Cargo.toml` 为 `bevy_asset` 打开的：资源读取在任务池里跑。网页上任务池是同一个线程。

**我们自己开的线程**，逐个判定（规则见第 2 节）：

| 线程名 | 位置 | 做什么 | 和游戏线程共享了什么 | 判定 | 要改什么 |
|---|---|---|---|---|---|
| `xlqy-native-websocket` | `platform/native/connection.rs:81` | socket 收发，**还在这里解码和分派每一帧** | 通过 `inbound/*` 写 `FBS_WORLD`、`FBS_WORLD_REVISION`、`SESSION_INBOX`、`UI_INBOX`、`MOVE_INBOX`、`PENDING_ANIM`、`ASSISTANT_SERVER_VIEW` 等；断线时直接写 `SESSION_INBOX`（:100）；`Arc<AtomicU8>` 状态、`Arc<AtomicBool>` 取消、`Arc<Mutex<Option<Instant>>>` 最后一帧时间 | **要改**，最大的一处 | 只做 socket 和 `ClientLink`，把完整的帧和连接事件放进队列；状态和时间随事件送回 |
| `xlqy-native-send-once` | `connection.rs:242` | 退出登录时另开连接发一帧 | 无，只打日志 | 允许 | 归入连接服务 |
| `xlqy-audio` | `platform/native/audio/device.rs:21` | 拥有输出设备 | 命令走 `mpsc`（`audio/mod.rs:30` 的 `COMMANDS`）；`ENDED`、`HELD` 两个原子量（:32、:34） | 允许，小改 | `ENDED` 改成回复队列里的“曲子放完” |
| `xlqy-egui-assets-0/1` | `platform/native/local_assets/egui_bytes.rs:37` | 给 egui 读包里的图片 | `Arc<Mutex<CacheState>>`，egui 取图时读 | 允许（不碰游戏状态），小改 | 缓存只在 egui 那一步读；以后改成回复队列 |
| `xlqy-native-map` | `platform/native/resources.rs:23` | 读地图帧 | 直接写 `MAP_INBOX`、`SESSION_INBOX` | 要改（小） | 回复走队列 |
| `xlqy-file-dialog` | `platform/native/file_dialogs.rs:6` | 系统文件对话框 | 回调在这个线程里改 `ASSISTANT_SERVER_VIEW` 并发包（`assistant_window/file_text.rs:15-27`、`config_file.rs:1-7`） | **要改** | 线程只交回字节或“写好了”；解析、改状态、发包回到游戏线程 |
| `xlqy-server-exit` | `crates/desktop-shell/src/server.rs:108` | 等本地服务端退出 | 回调在这个线程里弹错误框并 `process::exit(1)`（`platform/native/desktop_shell.rs:66-69`） | **要改** | 发“服务端退出”事件，游戏线程弹框、正常退出 |
| `xlqy-server-output` ×2 | `server.rs:187` | 服务端输出写日志 | 只写日志 | 允许 | |
| `xlqy-in-use` | `crates/desktop-shell/src/inuse.rs:33` | 每隔一会儿重试 `.inuse` 锁 | 无 | 允许 | |
| `xlqy-log` | `crates/desktop-shell/src/console_capture.rs:16` | stdout/stderr 转日志文件 | 无 | 允许 | |
| 测试服务端 | `connection/unix.rs:80`、`:117` | 测试里的假服务端 | — | 只在 `cfg(test)`（:43） | |
| Bevy 任务池 | `bevy_asset` | 读包、解码、合成帧（`local_assets/bevy_reader.rs` 的 `Mutex<SheetCache>`） | 只碰读取器自己的缓存；结果由 Bevy 资源系统交回 | 允许 | 加检查：读取器不碰游戏全局 |
| 显卡驱动线程 | wgpu、Metal、DX12 | | | 不归我们管 | 只经 wgpu 的接口交数据 |
| 系统音频回调 | rodio 里的 cpal | 混音 | 只读 rodio 的音源 | 不归我们管 | 只经 rodio 的接口交数据 |

**共享的全局状态**：`client/src` 里有 107 个单行声明的 `static`，类型带 `Mutex`、原子量或 `LazyLock`（平台目录外 83 个），另有 13 个 `thread_local!`。最常用的 `FBS_WORLD` 在 42 个非测试文件里被引用 93 次。它们今天加锁，主要是因为原生连接线程会写；网页上这些锁从来不会争用。

网页一侧：`createImageBitmap`（`platform/web/package_source/native_decode.rs`）、fetch、IndexedDB 的活在浏览器自己的线程里做，结果作为 Promise 回到主线程。没有 Web Worker。

---

## 2. 线程：一个线程拥有游戏

### 2.1 规则

**一个线程（游戏线程）拥有全部游戏状态和画面状态。** 网页上它是页面主线程，原生上它是 winit 的主线程。

这是 Redis 的做法：单线程处理所有命令，没有锁，顺序就是正确性。服务端已经这样做了：realmkit 的 `engine-host` 里，一个 `Owner` 任务拥有一块状态，所有改动都是排队执行的 job，需要借用调用方数据时拿 `Lease`（`engine/host/src/lib.rs` 开头的说明）。客户端的负载比服务端小得多，一个线程够用。

**别的线程只能是“工人”：**

- 拿走一份**自己的**输入（`Vec<u8>`、路径、文件名），交回一份**自己的**输出，经过队列。
- **不读也不写**游戏状态、ECS 的资源和实体、世界快照、任何收件箱。
- 队列只在每帧**一个固定的点**被游戏线程取：`First` 里的 `PlatformSet::Pump`。游戏线程往外发的请求在 `Last` 里的 `PlatformSet::Flush` 交出去。
- 工人不能阻塞游戏线程：游戏线程从不等待工人。

**每种工人活都要有网页的执行方式**，同一段代码两边都能跑：

| 执行方式 | 用在哪 | 网页 | 原生 |
|---|---|---|---|
| 浏览器异步 | 联网、取文件、解码图片 | fetch、IndexedDB、`createImageBitmap`，Promise 回到主线程 | 工人线程或 Bevy 任务池 |
| 主线程切片 | 纯计算（合成帧、解 zstd） | 在本帧预算里做一片，剩下的下一帧（已有：`package_assets/build_budget.rs` 的 `WASM_FRAME_BUDGET_MS = 10`） | 同一个函数放进任务池，一次做完 |
| 系统自带线程 | 音频输出、显卡提交、文件对话框 | 浏览器负责 | rodio、wgpu、rfd 各自的线程 |

原生多出来的只是“更快做完”，不是“另一种做法”。

### 2.2 为什么

- **网页只有一个线程**。如果原生依赖多线程才正确，网页上就是另一套逻辑。规则让两边是同一套。
- **一帧看到的是一个世界**。现在原生的连接线程可以在两个系统之间改 `FBS_WORLD`：画角色时是旧位置，画血条时是新位置。网页不会这样，因为 JS 回调不会打断一帧。
- **可测**。单线程 + 队列，测试只要往队列里放东西、跑一帧、看结果。
- **锁可以去掉**。今天 83 个带锁的全局在平台目录外，都是因为“也许别的线程会碰”。规则成立以后，它们可以变成普通字段或 Bevy 资源。

### 2.3 网页的一个特例：隐藏的标签页

普通浏览器里，标签页隐藏后 `requestAnimationFrame` 停了，Bevy 不出帧。今天网页在 `onmessage` 回调里分派，所以心跳和 ping 照常（`runtime/latency/mod.rs` 的 `heartbeat_received` 注释）。

规则下：网页的 `Pump` 既在每帧开头跑，也在 socket 回调里跑——**只有在最近 1 秒没有出帧时**。两处都在游戏线程上，都不在一帧中间，规则不破。为了能这样做，收包分派要能在 ECS 之外调用（今天就是），世界快照在迁成 Bevy 资源之前先留在单线程的存储里。

### 2.4 每帧的时间预算

- 60 Hz 下一帧 16.7 毫秒。“晚到”沿用 [../desktop-smoothness.md](../desktop-smoothness.md) 的定义：超过 1.5 个刷新间隔。
- **`Pump`（应用所有网络帧和工人回复）：p99 不超过 2 毫秒**。单个回复（一次大的世界快照）超过 4 毫秒就记一条日志。
- **网页的切片工作**沿用现有的 10 毫秒（`WASM_FRAME_BUDGET_MS`），给 Bevy 和 egui 留 6.7 毫秒。
- 整帧游戏线程 CPU 时间：先量再定。第一次量出杭州城走路的 p95，加 20% 作为上限，以后只降不升。

**怎么量**：原生用 `XLQY_NATIVE_PERF_OUT`（`platform/native/perf_probe.rs`，已经按阶段写 `frame <阶段> <毫秒>`），加一行 `pump <毫秒>`；网页用 `tools/perf/frame_pacing.mjs`，同一个计时通过调试接口读出。场景、窗口大小、阶段（站 10 秒、走 54 秒）和 [native-desktop.md](native-desktop.md) 的测量一样。

### 2.5 第二个线程真的值得的地方

**运行时解码大图。** 没有在安装时转成 XSF 的图集，一张最大 64 MiB（[../desktop-smoothness.md](../desktop-smoothness.md)）。在游戏线程上解，一次就是好几帧。地图图块已经决定在安装时解好（[native-desktop.md](native-desktop.md) 的 XSF/XSM/XSB），剩下的主要是网页玩家在线拉资源、以及没有转换的图集。

它仍然符合规则：输入是压缩字节，输出是像素，经过 Bevy 资源系统的队列在固定点交回；工人不碰游戏状态。网页的执行方式是 `createImageBitmap` 加按预算分片的回读（已有）。

除此以外，游戏逻辑本身（走路、战斗表现、界面投影）都不该进别的线程。服务端算规则，客户端只算表现。

### 2.6 自动检查

| 检查 | 怎么做 | 起点 |
|---|---|---|
| Bevy 不并行跑系统 | CI 跑 `cargo tree -e features -i bevy_ecs`、`-i bevy_render`，出现 `multi_threaded` 就失败；平台插件里对主调度显式 `set_executor(SingleThreadedExecutor::new())`，写明意图 | 今天都没开 |
| 只在允许的地方开线程 | `client/tests/thread_ratchet.rs`：生产代码里的 `thread::spawn`、`thread::Builder` 只能出现在名单里的工人文件（`platform/native/workers/`、`crates/desktop-shell`） | `client/src` 6 处，`desktop-shell` 4 处 |
| 共享状态只减不增 | 同一个测试数 `static` 里的 `Mutex`、`RwLock`、原子量，按目录钉住，只许下降 | 107 |
| 游戏状态只在游戏线程碰 | `GameCell<T>`：启动时记下游戏线程的 id，调试构建里每次取用都 `debug_assert!` 线程相同。先包 `FBS_WORLD` 和收件箱 | — |
| 队列只在固定点取 | `WorkerQueue<T>::drain(&mut self, _: PumpToken)`；`PumpToken` 只能在 `platform/*/pump.rs` 里构造，别处编译不过 | — |

---

## 3. 分层和平台接口

### 3.1 四层

```
纯游戏核心      crates/core、movement、app、wire       不依赖 Bevy，不依赖平台
     ↑
Bevy 画面层     client/src（除 platform/web、native）   只经过平台接口碰外界
     ↑
平台接口        client/src/platform/contract/          类型、消息、资源，没有 cfg
     ↑
平台实现        platform/web、platform/native、platform/test
```

依赖只向上。手机端（Godot）在核心层之上自己画，不经过 Bevy 层；它将来可以复用平台接口里与 Bevy 无关的部分（连接、收包）。

### 3.2 接口的形状

**不用 trait 对象，用消息。** 原因：

- 网页的 socket、音频元素都不是 `Send`，放不进普通的 Bevy 资源；返回 future 的 trait 在两个目标上的 `Send` 要求也不同。
- 消息让顺序明确：请求在 `Flush` 交出，回复在 `Pump` 进来，和第 2 节的规则一一对应。
- 测试只要写消息、读消息。

只有两种例外可以是普通函数或 trait：启动时就定死的值（启动配置），和纯的读（时钟、已有的 `package_assets::PackageRead`）。

每个平台实现一个插件：`WebPlatformPlugin`、`NativePlatformPlugin`、`TestPlatformPlugin`。`client/src/platform/mod.rs` 里是整个 `client/src` 唯一选目标的 `cfg`；`main.rs` 只写 `app.add_plugins(platform::Plugin)`。

```rust
// client/src/platform/contract/mod.rs：两边共用，没有 cfg
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum PlatformSet {
    /// First：平台 → 游戏。取所有队列，写回复消息。
    Pump,
    /// Last：游戏 → 平台。交出这一帧的请求。
    Flush,
}
```

### 3.3 服务

| 服务 | Rust 形状 | 网页 | 原生 | 线程 | 出错时 | 测试替身 |
|---|---|---|---|---|---|---|
| **连接** | 请求：`LinkCommand::{Open{url}, Send(Vec<u8>), Close, SendOnce{url, frame}}`；回复：`LinkEvent::{Opened, Frame(Vec<u8>), Closed(CloseReason)}`；资源 `LinkStatus{state, last_frame_ms}` | `web_sys::WebSocket`；回调只往队列放；`ClientLink` 拆帧 | 工人线程，tungstenite（TCP、TLS、macOS 的 Unix socket），`ClientLink` 拆帧 | 网页：主线程回调；原生：一个工人 | `CloseReason::{NoEnvelope, Malformed, TooLarge, Io(String), ServerGone}`；未连上时 `Send` 返回 `NotOpen`（同今天 `try_send_bytes`） | `FakeLink`：记下发出的帧，测试塞进服务器帧（`xlqy_wire::encode_*`） |
| **收包**（共用，不是平台服务） | `runtime/inbox/receive.rs` 的 `dispatch(frame, &mut ReceiveCtx)`；`ReceiveCtx` 只有发送、日志、观测三个口子 | — | — | 游戏线程，在 `Pump` 里 | 解码失败记日志，丢掉这一帧（同今天） | 直接调用 |
| **资源** | 一棵虚拟路径树 `xlqy://static/<相对路径>`（`AssetReference`）；Bevy 资源源 `xlqy` + egui 加载器 + `PackageRead`；消息 `AssetsWanted`、`Prefetch{map}`；资源 `AssetProgress`、`AssetCaps{pack_import, ...}` | fetch + IndexedDB + XSF/XSM/XSB，主线程切片 | 磁盘（`PackageAssets`）或 HTTP（`HttpPackage`）；XSF/XSM/XSB 待做；任务池 | 网页：主线程 + 浏览器异步；原生：任务池 | `AssetError`（已有）；缺文件的策略见第 6 节 | `MemoryPackage`（已有，`package_assets/memory.rs`） |
| **小存储** | 启动时整个读进资源 `Stored`；写是消息 `StoreWrite{key, Option<String>}`，在 `Flush` 交出；键是 `desktop_shell::StoredValue` 那一组（设置、语言、记住的用户名、记住的登录） | localStorage（键名不变：`xlqy.options` 等）；`file:` 页面不记登录 | `<窗口数据目录>/native/` 下的文件 | 游戏线程；写文件小，原生可以同步写，也可以交给工人 | 读不到当作没有；写失败记日志，不打断游戏 | 内存表 |
| **声音** | 请求：`AudioCommand::{Music{path}, StopMusic, Effect{path, gain}, Preload{path}, Hold, Resume}`；回复：`AudioEvent::MusicEnded` | `HtmlAudioElement`（今天在 `music/player.rs`、`vfx/sound.rs`） | rodio 工人线程（`audio/`） | 原生：工人 + 系统回调 | 没有设备时静音，过一会儿重试（同今天） | 记下命令 |
| **剪贴板和输入法** | 剪贴板交给 egui；输入法：资源 `ImeArea`（光标框），文字经 egui 事件进来 | 页面的复制粘贴事件；浏览器文字代理（`screen_ui/ime/web.rs`） | `bevy_egui` 的 `manage_clipboard`；winit 的 `Ime` 事件 | 游戏线程 | 不可用时没有输入法，普通键盘照常 | winit `Ime` 事件（已有 `screen_ui/ime/window_tests.rs`） |
| **窗口生命周期** | 资源 `WindowLife{hidden, focused}`；请求 `WindowCommand::{FrameCap(u32), ScreenMode(..), Close}`；启动时的窗口描述 | `web/frame_driver.js`、页面事件 | winit + `window_state.rs`（macOS 的 Cmd+H） | 游戏线程 | 查不到当作看得见 | 可设置的资源 |
| **文件对话框** | 请求 `FileRequest::{Open{ext}, Save{name, bytes}}`；回复 `FileReply::{Opened(Vec<u8>), Saved, Cancelled, Failed(String)}` | `<input type=file>`、Blob 下载 | rfd，工人线程 | 原生：工人 | `Failed` 交给界面显示（同今天的提示文字） | 预设回复 |
| **错误报告** | `report(kind, detail)`；系统设置里的开关；panic 钩子由平台装 | `xlqyReport` 桥（`runtime/crash_report`） | panic 写文件，下次启动再发（[native-desktop.md](native-desktop.md)：没做） | panic 钩子可能在任何线程：只写文件或调桥，不碰游戏状态 | 发不出就算了，不影响游戏 | 记下报告 |
| **时钟和时区** | 纯函数：`monotonic_ms()`、`local_time()` | `performance.now()`、`js_sys::Date` | `Instant`、`localtime_r` / Windows API | 任意，纯读 | 不会失败 | 固定时钟（realmkit `engine-clock` 有可控时钟） |
| **启动配置** | 启动前插入的资源 `StartupConfig`：服务器地址、资源根、镜像、开关表（调试、缩放、资源开关）、平台种类、测试用登录 | URL 参数 + `<meta>` | 环境变量 + 桌面外壳 | 只读 | 缺必需项时启动就报错（同今天 `validate_startup`） | 直接构造 |
| **桌面外壳** | 资源 `Shell{play_mode, local_server}`；请求 `ShellCommand::{SwitchMode(PlayMode), CloseAfterLogout}`；回复 `ShellEvent::{ServerReady, ServerExited(String)}` | Electron 页面参数 `desktop-shell=electron`；普通网页：没有外壳 | `crates/desktop-shell` | 服务端进程由工人看着，事件回游戏线程 | 服务端退出：游戏线程弹框后正常退出（今天在工人线程里 `exit(1)`） | 预设事件 |
| **测试观测**（可选） | `Observe` 消息：动作结果、渲染报告、资源快照 | `window.xlqy_*` | 写到 `XLQY_*` 指定的文件或标准输出 | 游戏线程 | — | 读消息 |

“测试观测”不在最初的列表里，但第 1.3 节里它是最大的一类。把它做成服务，原生的场景测试就能用同一套观测。

---

## 4. 规则和自动检查

都放在 `client/tests/`，写法照现有的棘轮（`layering_ratchet.rs`、`module_size_ratchet.rs`）：钉住今天的数，只许变小。

| 规则 | 检查 | 起点 → 终点 |
|---|---|---|
| 平台 `cfg` 只在平台目录 | `platform_cfg_ratchet.rs`：数 `client/src` 里 `target_arch = "wasm32"`、`godot_host`、`cfg(unix)`、`cfg(windows)`、`target_os` 的文件和行，不算 `platform/web`、`platform/native`、`platform/mod.rs`；按目录钉住 | 70 个文件、252 行 → 0 |
| 平台接口只从平台目录进来 | 同一个测试数 `net::` 的使用者 | 平台目录外 33 个文件 → 0（换成接口消息） |
| 只有一条收包路径 | `receive_path.rs`：`S2cKind::Heartbeat` 的 match 分支在 `client/src` 只能出现在 `runtime/inbox/receive.rs` | 今天 2 处 → 1 |
| 两边跑同一组场景 | 场景清单一份；原生无窗口运行器每个 PR 都跑大部分流程；浏览器只跑网页层 | 见下 |
| 依赖方向 | `dependency_direction.rs` 读各 crate 的 `Cargo.toml`：`core`、`movement`、`app`、`wire` 不许依赖 `bevy`、`web-sys`、`wasm-bindgen`、`js-sys`、`tungstenite`、`rodio`、`rfd`、`winit`、`xlqy-desktop-shell`；`desktop-shell` 不许依赖 `bevy` | 今天都满足，钉住 |
| 线程 | 第 2.6 节 | |

**同一组场景怎么分工：**

- **原生、无窗口**：`TestPlatformPlugin` + 真的本地服务端，跑登录、进图、走路、打怪、商店、摆摊、助手、断线重连。今天已有的起点：`platform/native/screenshot_probe/scenario/`（用界面事件登录、注入 Bevy 输入），和 core 里的 `Sim`（`crates/core/src/sim.rs`）。
- **浏览器**：只查网页层自己的事：WebSocket 开关和重连、fetch 和 IndexedDB、资源包、localStorage、输入法文字代理、音频解锁、页面参数，再加一两条完整的冒烟流程。
- 今天的浏览器门禁有 63 个任务（`tools/e2e/browser_jobs.txt`）。原生覆盖一条流程，就从浏览器里拿掉对应的一条；不一次性砍。

---

## 5. 步骤

每一步都能单独合并、单独发布，网页行为不变。行数是改动量的估计，不是时间。

| # | 做什么 | 网页为什么不变 | 量 |
|---|---|---|---|
| 1 | **两个棘轮 + 一个 CI 检查**：`platform_cfg_ratchet.rs`（70/252）、`thread_ratchet.rs`（线程 10 处、共享 static 107）、`cargo tree` 查 `multi_threaded` | 只加测试 | 约 250 行 |
| 2 | **原生收包回到游戏线程**：连接工人只放帧和事件进队列，`Pump` 里分派；地图、文件对话框、服务端退出也改成回复队列 | 只改原生 | 约 250 行 |
| 3 | **一条收包路径**：把网页的 `dispatch_s2c` 原样搬到 `runtime/inbox/receive.rs`，两边都调；删掉 `platform/native/inbound/`；第 1.4 节每条差别一个测试 | 网页的代码是搬过去的，不是重写；浏览器门禁全跑 | 新增约 700，删除约 1,300 |
| 4 | 接口骨架（`PlatformSet`、三个插件）+ 小存储 + 时钟和时区 + 日志统一 | localStorage 键名不变 | 约 400 行，去掉 7 个文件的 cfg |
| 5 | 声音 + 窗口生命周期（帧率上限、最小化、全屏、窗口描述） | 页面实现原样搬进 `platform/web` | 约 450 行，7 个文件 |
| 6 | 启动配置 + 桌面外壳（`runtime_config` 一组、`play_mode`） | URL 参数含义不变 | 约 500 行，8 个文件 |
| 7 | 测试观测：`window.xlqy_*` 背后的代码进 `platform/web/debug`，共用部分成为观测服务 | 调试接口名不变 | 约 400 行（多是搬动），9 个文件 |
| 8 | 剩下的：错误报告、输入法、文件对话框、渲染能力、资源小项、`dead_code` 清理；平台 cfg 棘轮到 0 | 同上 | 约 500 行 |
| 9 | 原生读 XSF/XSM/XSB（`package_assets` 去掉 wasm cfg） | 读取器本来就是网页在用的那份 | 约 300 行加测试 |
| 10 | 同一组场景：原生无窗口运行器跑主要流程，浏览器门禁逐条收缩 | 浏览器门禁照跑，直到原生接住 | 约 1,500–2,500 行（同 [native-desktop.md](native-desktop.md) 的估计） |
| 11 | （可选）手机端用同一份收包：先把 `runtime/inbox` 拆成不依赖 Bevy 的 crate | 不碰网页 | 约 600 行 |

第 1 步最小，不改任何产品代码。第 2、3 步是原生能替换 Electron 之前必须做的（[native-desktop.md](native-desktop.md) 的风险表已经这么说）。第 4–8 步可以穿插在别的工作里，每次一个服务。

---

## 6. 以后做成框架

### 6.1 可以进 realmkit 的

realmkit（公开仓库 `Shuozeli/realmkit`，MIT）已经有客户端的一半：`engine-client`（会话阶段 `PhaseGate`、重连退避 `Backoff`，没有任何依赖，265 行）和 `engine-wire` 的 `ClientLink`（信封、拆帧、ping 回答）。XLQY 的客户端已经在用这两个：`engine-client` 在 `crates/app`、`crates/wire`，`engine-wire` 在 `client/Cargo.toml`，都钉在 rev `6e7492c`。

将来可以加一层“客户端平台”，只放与游戏无关的：

| 放进去的 | 理由 |
|---|---|
| 连接服务的消息和两份实现（网页 `WebSocket`、原生 tungstenite 工人），内部用 `ClientLink` | 只搬字节，不认识游戏协议 |
| 工人队列 `WorkerQueue`、`PumpToken`、`GameCell` 和第 2 节的线程规则 | 和游戏无关 |
| 小存储（键值）、时钟、窗口生命周期的消息定义 | 和游戏无关 |
| 测试替身（`FakeLink`、内存存储、固定时钟） | 第二个游戏同样需要 |

分两个 crate：不依赖 Bevy 的部分（消息、队列、连接实现）和一个薄的 Bevy 插件。realmkit 今天没有任何 crate 依赖 Bevy，Bevy 插件要单独放，不能让服务端 crate 跟着变重。

### 6.2 留在 XLQY 的

- 收包分派（认识 XLQY 的每一种帧）、世界快照、界面。
- XSF/XSM/XSB 包格式、内容目录、资源虚拟路径的具体内容。
- 桌面外壳：数据目录名、和 Electron 版互认的锁文件、启动器的约定。
- 错误报告的格式和脱敏规则。

### 6.3 为什么要等

- **接口还会变**。第 3–8 步每一步都可能改消息的样子。放在另一个仓库里，每改一次要两边提交、改钉住的 rev（XLQY 现在钉在 `6e7492c`，realmkit 已经到 `46add3f`）。
- **一个用户的接口是自说自话**。realmkit 的 README 说，`examples/demo-game` 只用引擎来做，就是为了让引擎“保持诚实”。今天 demo 的客户端（`examples/demo-game/src/client.rs`，211 行）是 tokio 上的无界面客户端，用不到窗口、声音、资源。要等它有了一个网页加原生的前端，平台层才有第二个用户。
- 所以：**第 8 步做完、接口几个版本没变、demo 有第二个前端之后再搬**。在那之前，接口留在 `client/src/platform/contract/`，写的时候就不提 XLQY 的名字，搬的时候只是挪目录。

### 6.4 许可证和公开仓库

- 两个仓库都是 MIT（“XLQY Contributors”），搬代码不需要改许可证。
- 新加的依赖：tungstenite、rfd、web-sys 是 MIT 或 MIT/Apache；rodio 里的 Symphonia 是 MPL-2.0（只要求改过的那些文件公开，MIT 项目可以用，但要在许可说明里列出来）。声音实现留在 XLQY，就不把它带进 realmkit。
- realmkit 的 crate 不提 XLQY 的名字。搬过去的代码、测试和文档里不能有游戏名、服务器地址、私人路径；测试用 `example.com`、`127.0.0.1`、RFC 5737 地址。
- 两个仓库都是公开的，所有提交都等于发布。

---

## 7. 风险和要定的事

### 7.1 风险

| 风险 | 怎么办 |
|---|---|
| 第 3 步合并收包时，原生跟着网页走，可能把原生试用版修好的东西改回去 | 第 1.4 节每条差别先写测试，再合并；原生更好的两个做法（4 MiB 上限、丢掉没有请求号的地图和路径帧）各自单独一步改到网页上，过浏览器门禁 |
| 隐藏标签页里 `Pump` 不跑 | 第 2.3 节：没有出帧时在 socket 回调里跑 |
| 收件箱改成队列以后，某个系统读的时机变了，界面晚一帧 | `Pump` 在 `First` 的最前面；浏览器门禁全跑 |
| 手机端用 `#[path]` 借了 `client/src` 的 24 个模块（`crates/godot-client/src`），改这些模块会影响手机 | 每步跑手机端的测试；第 11 步把借的部分变成 crate |
| 规则太严，某个真需要的多线程被挡住 | 第 2.5 节的例外方式：工人 + 队列 + 网页执行方式。三者都有就允许 |

### 7.2 要定的事（附我的建议）

1. **线程规则（第 2 节）定不定？** 建议：定。它和服务端的做法一样，也是原生能替换 Electron 的前提。
2. **合并收包时，两边不一样的地方听谁的？** 建议：听网页的（线上一直在跑），所以第 3 步网页行为不变。原生更好的两个做法（4 MiB 上限、丢掉没有请求号的地图和路径帧）之后各自单独改到网页上。每条差别都有测试。
3. **浏览器门禁要不要收缩到只查网页层？** 建议：要，但一条一条来：原生无窗口场景接住一条流程，才拿掉浏览器里对应的那条；网页层的检查和一两条冒烟流程永远留着。
4. **手机端（Godot）要不要接同一份收包？** 建议：要，但排在最后（第 11 步）。它现在是第三份收包代码，迟早会走样；画面层不用统一。
5. **第 1 步（只加测试的两个棘轮）能不能现在就做？** 建议：能。它不改产品代码，只是把今天的数钉住，防止设计期间继续变多。其余步骤等你说实施再开始。
