# 桌面版去掉 Electron：原生客户端设计

状态：实验（2026-12-17 起）。没有发布，也没有替换任何东西。发布的桌面版仍是 Electron。

起因：想让桌面版既不用 Electron，也不用 Tauri。前期测量见 [../native-desktop-client-experiment.md](../native-desktop-client-experiment.md) 和 [original-image-pipeline.md](original-image-pipeline.md)。

## 一句话

游戏客户端本来就是 Bevy（Rust）写的，现在编成 WASM 放在 Electron 里跑。改成直接编成本机程序，把 Electron 外壳做的事用一个不依赖 Bevy 的小 crate（`client/crates/desktop-shell`）补上。游戏画面、界面、规则都不重写。

## 什么不变

- **Bevy 0.19、wgpu、winit、egui**：画面和界面的代码两边共用。macOS 走 Metal，Windows 走 DX12。
- **服务端仍是子进程**：单机版照旧启动同一个 `server`，用 stdin 的 `shutdown` 命令存档退出。不放进同一个进程，原因：服务端崩溃不会带走客户端，存档路径和现在完全一样，也不用把两个工作区的依赖合到一起。
- **启动器核心库 `xlqy-launcher-core`**：下载、校验、安装、更新、修复、多版本目录都不改。它只认清单里的 `launch.executable` 和 `launch.args`，所以换成原生程序不需要改启动器。
- **内容目录**：`<版本>/content/{data,assets}`，原生程序直接读同一份文件。
- **网页版**：继续用 WASM，行为不变。

## 差距表

对象：`client/` 里每个 `cfg(target_arch = "wasm32")` 和每个原生一侧返回空值、`None` 或什么都不做的分支。"开始时"是 2026-12-17 的 main，"试用版"是这个分支做完以后。

| 功能 | 开始时 | 试用版 |
|---|---|---|
| 地图、角色、技能、界面、走路、战斗 | 有 | 有 |
| 登录、选角色、断线重连 | 有，但重连时画面变空白 | 有。新连接的第一份世界总会放好角色；断线重连没有在真机上拔网线试过 |
| 背景音乐（`music/player.rs`） | 没有，函数是空的 | 有（rodio，单独一个线程）。两台机器的日志里都有登录曲和杭州城的曲子 |
| 技能和制作音效、选角色语音（`vfx/sound.rs`、`play_sound`） | 没有 | 有，和音乐同一个线程。只看了日志和测试，没有人耳听过 |
| 联网版/单机版切换（`runtime_config/play_mode`） | 没有 | 有。试用包编译时定成默认单机版（`XLQY_DEFAULT_MODE=offline`） |
| 启动本地服务端 | 没有，要自己起 | 有（`desktop-shell::server`）。正常退出存档；强杀客户端后服务端 1 秒内自己退出，两台机器都试过 |
| Windows 连本地服务端 | 只认 Unix socket，连不了 | 有，127.0.0.1 |
| 记住登录状态、记住用户名（`stored_login.rs`） | 不存 | 有，存在 `<窗口数据目录>/native/` |
| 系统设置（`options_pref.rs`） | 存在 `~/.config`，Windows 没有 `HOME` 时不存 | 有，`native/options.ini` |
| 界面语言 | 只认环境变量，不记住选择 | 有，`native/locale`；第一次按系统语言 |
| 商店窗口、商城（`shop_windows::receive`） | 服务器的货单到了，窗口不打开 | 有，按网页版的规则接上；没有逐个窗口点过 |
| 摆摊：看别人的摊位、留言（`VendingView`、`VendingWords`） | 窗口不打开 | 同上 |
| 帧率上限 | 不生效 | 有：每隔几次刷新画一帧，均匀计时（有测试，没有在真机上量过） |
| 最小化时不画、不出声（`window_idle`） | 没有，一直当作看得见 | 有：不画、静音，每 40 毫秒走一拍（量过：两台机器都是每秒 24–25 次） |
| 寻路 | 走 HTTP `/path`；网页版早已改走游戏连接 | 走游戏连接，和网页版相同 |
| 复制、粘贴 | 没有（`bevy_egui` 的剪贴板功能没开） | 有（`manage_clipboard`） |
| 中文输入法 | 走 winit，没人测过 | 有测试：用 winit 的 `Ime` 事件驱动真的输入框（`screen_ui/ime/window_tests.rs`）。要人试的见下 |
| 助手设置的读取/保存文件 | 提示"仅在 Web 游戏中可用" | 有，系统的文件对话框（rfd），读 GBK 的旧文件 |
| HUD 的"时间" | Windows 上显示 UTC | 本地时间 |
| 多开、占用标记、日志 | 没有 | 有，锁文件和 Electron 版互相认得 |
| 错误报告（`runtime/crash_report`） | 没有 | 没做 |
| 内容从远端按需下载（`--asset-origin`） | 有 HTTP 读取，没有磁盘缓存 | 没做 |
| 安装时转好的图片包（XSF、XSM、XSB） | 不读，直接解码 PNG | 没做 |
| 游戏线程 | 一个，优先级同后台程序 | 一个（引擎默认会分给所有核，实测不会更快），优先级高于后台程序（macOS 的“用户交互”级，Windows 的“高于标准”）；绘图另有一个线程 |
| 程序图标 | 没有 | macOS 有；Windows 的 exe 还没有 |
| 提前读下一张地图（传送门、传送道具） | 没有 | 有：先解出下一张地图的小地图 |
| 进度条、IndexedDB、浏览器镜像、目录缓存 | 不需要：原生读本地文件 | 不需要 |
| 资源包导入面板 | 不需要：只有网页版有 | 不需要 |
| 调试命令 `window.xlqy_*`、`action_observation` | 不需要：只给浏览器测试用 | 不需要 |
| `web-facade` crate 里的 wasm 分支 | 不需要：手机和文字网页的接口 | 不需要 |

## 谁来接 Electron 的活

| Electron 文件 | 做什么 | 原生怎么做 |
|---|---|---|
| `content.js` | 找内容目录（`--xlqy-content`、`XLQY_CONTENT_DIR`、包内），检查必需文件 | `desktop-shell::content`，规则和提示文字相同 |
| `content_bridge.js`、`preload.js` | 页面通过 IPC 读文件 | 不需要，`local_assets::PackageAssets` 直接读盘，已有越界和软链检查 |
| `mode.js` | 联网版/单机版、服务器地址、语言参数 | `desktop-shell::mode` |
| `server_child.js` | 启动服务端、等它就绪、存档退出、超时强杀 | `desktop-shell::server` |
| `socket_gate.js` | 页面的连接等服务端就绪 | 连接线程等 `ServerReady` |
| `instance.js` | 最多 8 个窗口，单机版只能开一个 | `desktop-shell::instance`，锁文件名和加锁方式相同，两种客户端互相认得 |
| `inuse.js` | `.inuse-<slot>` 锁，启动器据此知道版本在用 | `desktop-shell::inuse`，同一种系统锁 |
| `logs.js` | 滚动日志，5 MB × 5 个 | `desktop-shell::logs` |
| `window_hidden.js` | 最小化或隐藏时通知页面 | 客户端直接问 winit：最小化或隐藏 |
| `crash_report.js` | 把主进程错误发到 Sentry，去掉隐私 | 格式化、脱敏、开关放进 `desktop-shell::crash_report`；Rust panic 写成文件，下次启动再发 |
| `menu.js` | 开发者菜单：打开日志 | 不做菜单。日志路径写在日志第一行；以后可放进系统设置 |
| `remote_assets.js` | 远端资源加磁盘缓存 | 不做。桌面玩家都用启动器装好的内容 |
| `i18n.js` | 外壳提示的英文 | 用到的几句放进 `desktop-shell` |
| `page_hooks.js` | 自动测试用 | 测试版里的后台模式（见“自动测试”） |

### 本机连接：127.0.0.1

单机版的服务端监听 `127.0.0.1` 的随机空闲端口，Windows 和 macOS 用同一条路。

- **为什么不用命名管道**：服务端和 WebSocket 库现在只支持 TCP 和 Unix socket，命名管道要在服务端加一种监听方式，测试也要多一套。127.0.0.1 是 Electron 版现在就在用的方式，规则已经在线上跑过。
- **谁能连**：Electron 版允许来源 `http://xlqy.local`。原生客户端不发 `Origin`，所以启动服务端时把 `XLQY_WEB_ORIGINS` 设为空。结果是任何网页都连不上，比 Electron 版更严。本机的其他程序能连，这一点两个版本一样。
- macOS 的 Unix socket 仍然可用（`XLQY_NATIVE_UNIX_SOCKET`），留给现有的脚本测试。

### 自动测试

用 `--features stage` 编译的测试版有一个后台模式（`platform/native/stage`），发布的包里没有它：

- 游戏画到一张图里，不开窗口，也不碰电脑的鼠标、键盘和扬声器。Linux 上没有屏幕也能跑。
- 脚本通过 127.0.0.1 的一个端口发命令（`remote.rs` 开头有清单）：移动鼠标、按键、输入文字、读画面报告、截图。命令走游戏平时收输入的那条路。
- 能录像：画面每帧都录，声音从混音器直接取，两边用同一个节拍对齐。编码在自己的线程里，跟不上就少录几张，不让游戏等。
- `pace` 命令返回每帧的间隔和游戏线程用掉的时间，用来和网页版比流畅度。

没有窗口的程序在 macOS 上算后台程序：电脑一忙，系统会让它一次停几十毫秒，量出来的慢帧是假的。所以后台模式每秒把自己登记成前台应用一次（`count_as_application_in_front`）。Windows 上的 Electron 正相反：隐藏窗口时每秒只画一两帧，比较时要显示窗口。

开关：`XLQY_STAGE=<宽>x<高>`、`XLQY_STAGE_PORT=<端口>`。

### 不留孤儿进程

服务端一直读 stdin。客户端正常退出时写 `shutdown`，等它存档；客户端被强杀或崩溃时，系统会关掉管道，服务端读到 EOF，自己存档并退出。这在两个系统上都成立，不需要 Windows 的 Job Object。Job Object 会直接杀掉服务端，反而来不及存档。

## 数据和存档放哪

正式替换时必须和 Electron 版用**同一批目录**，玩家才不会丢存档、设置和登录：

| | macOS | Windows |
|---|---|---|
| 数据目录（`<base>`） | `~/Library/Application Support/XLQY` | `%APPDATA%\XLQY` |
| 单机存档 | `<base>/save/save-3.0.sqlite3`（2.0 的 `save.sqlite3` 原样留着，不打开） | 同左 |
| 第 N 个窗口的数据 | `<base>/instances/<N>` | 同左 |
| 锁 | `<base>/instances/slot-<N>.lock`、`offline.lock` | 同左 |
| 日志 | `~/Library/Logs/XLQY` | `%LOCALAPPDATA%\XLQY\logs` |

**试用版用另一个目录名 `XLQY-native-trial`**，默认碰不到真正的存档。`XLQY_USER_DATA_DIR`、`XLQY_SAVE_DIR`、`XLQY_LOG_DIR` 可以改，和 Electron 版同名同义。

存档本身不用转换：服务端是同一个程序，SQLite 文件格式相同。

### 要搬的页面数据

Electron 的页面把这些存在 Chromium 的 localStorage 里（`<base>/Local Storage/leveldb`，每个窗口一份）：

| 键 | 内容 | 原生存在 `<窗口数据目录>/native/` 的哪里 |
|---|---|---|
| `xlqy.options` | 系统设置 | `options.ini`，文字格式相同 |
| `xlqy.locale` | 界面语言 | `locale` |
| `xlqy.remembered-account` | 记住的用户名 | `account` |
| 记住登录状态的键（`xlqy_app::STORED_LOGIN_KEY`） | 账号、角色、续登令牌，没有密码 | `login`，macOS 上权限 600 |

IndexedDB 不用搬：Electron 版关掉了资源缓存（`asset-store=off`），里面没有玩家数据。

搬法分两步，互相补充：

1. **先发一个会导出的 Electron 版本**：页面每次写这四个键，外壳同时写一份到 `native/`。换成原生之前至少留一个版本的时间。这一步简单可靠，因为是 Chromium 自己读自己的数据。
2. **跳过了那个版本的玩家**：原生程序第一次启动、发现 `native/` 不存在时，把 `leveldb` 目录复制到临时目录再读（纯 Rust 的 LevelDB 读取库），取出这四个键。读不出来就当作新玩家：要重新登录、重设设置，存档不受影响。

令牌放在文件里和放在 localStorage 里风险一样：两处都是当前用户可读的明文。以后可以换成系统钥匙串。

退回 Electron 时，localStorage 还在原处，玩家回到切换前的设置和登录；单机存档是同一个文件，两边都能读。

## 启动器：用 egui 代替 Tauri（这次不做）

现在启动器分两层：`xlqy-launcher-core` 约 1.5 万行 Rust，不依赖 Tauri；`xlqy-launcher` 只有约 890 行 Rust，加上约 760 行 HTML/JS/CSS 的界面和一张生成的翻译表。

建议新建 `xlqy-launcher-egui`，用 `eframe`（egui + winit，`glow` 后端）：

- **要写的**：主界面（安装、更新、开始、进度条）、设置（位置、镜像、语言、通道）、验证并修复、诊断、出错提示、安装位置选择、自更新后的重启。估计 **1,200–1,600 行 Rust**，加 300 行左右测试。核心库不用改，进度和错误已经是带类型的事件。
- **中文字体**：读系统字体（macOS 苹方，Windows 微软雅黑），不打包字体。
- **省下什么**：
  - Windows 不再需要 WebView2。现在 Windows 10 的部分电脑要先联网装运行时（引导程序约 2 MB，完整的运行时一百多 MB），离线完整版遇到没装的电脑会卡住。`webview2.rs` 和它的两个提示可以删掉。
  - 没有 WebView 的渲染进程，启动器自己少占约一百 MB 内存（估计，没有测）。
  - 程序大小差不多：现在约 4.5 MB，egui 版估计 5–8 MB。
- **风险**：`glow` 需要 OpenGL 2.1 以上，远程桌面和很老的显卡驱动可能没有，要留一个命令行安装的退路；屏幕阅读器支持要开 `accesskit`；自更新要能从 Tauri 版更新到 egui 版，包格式和签名不变，先在测试通道走一遍。

它和游戏客户端的替换互不依赖，可以先换游戏，后换启动器。

## 怎么发布

清单按产品、平台、版本发布，通道指向版本号，所以两种客户端可以并存：

1. **单独的测试通道** `native-beta`：版本号另编，指向原生包。内容目录的 blob 和正式版相同，下载只多原生程序。愿意试的玩家在启动器里换通道。此时数据目录仍是 `XLQY-native-trial`，或者先复制一份存档。
2. **导出版**：正式通道的 Electron 版加上"同时写 `native/`"。
3. **正式通道的 beta** 切到原生，数据目录改成 `XLQY`。
4. **stable 切换**。先 Windows 或先 macOS 都行，两个平台的通道是分开的。
5. **退路**：通道指回最后一个 Electron 版本，启动器按更新流程装回去。只要不改存档格式，玩家数据两边都能用。切换后至少两个版本内，服务端和存档格式的改动都要同时在两种客户端上验证。

## 风险

| 风险 | 怎么办 |
|---|---|
| 显卡驱动：wgpu 直接用 DX12/Vulkan，老显卡、虚拟机、远程桌面可能起不来。Chromium 有自己的软件渲染兜底 | 依次试 DX12、Vulkan、GL，最后 WARP；测试通道收集 `AdapterInfo`。这是最大的未知数 |
| 网页版和原生的收包代码是两份（`platform/web/mod.rs`、`platform/native/inbound/`），已经走样过：商店和摆摊窗口在原生上打不开 | 合成一份，放进 `runtime/inbox`，两边只留收发。替换之前必须做 |
| 没有浏览器的自动测试（CDP、`window.xlqy_*`） | 原生脚本场景要补到能跑主要流程；浏览器测试继续覆盖共用的代码 |
| 输入法候选框位置、各种第三方输入法 | 需要人在真机上试 |
| 杀毒软件误报未签名的程序 | 和现在的 Electron 版一样没有签名，影响要在测试通道看 |
| macOS 未签名程序 | 启动器下载的文件没有隔离标记，和现在一样 |
| 音频设备插拔 | 出错后重新打开默认设备，没有设备时静音运行 |

## 试用版（2026-12-17）

分支 `feat/native-desktop`，没有发布。试用包默认单机版，数据放在 `XLQY-native-trial`（macOS 在 `~/Library/Application Support`，Windows 在 `%APPDATA%`），日志在 `~/Library/Logs/XLQY-native-trial` 或 `%LOCALAPPDATA%\XLQY-native-trial\logs`。打包：`tools/native/package.py`；Windows 的路径映射和 macOS 一样（`tools/release_rustflags.sh`），程序里没有构建机的路径。

### 大小

| | Electron 0.8.41 | 原生试用版 |
|---|---|---|
| macOS arm64 程序（不含内容） | 352 MB | 114 MB（游戏 79 MB、服务端 35 MB） |
| Windows x64 程序（不含内容） | 462 MB | 95 MB（游戏 62 MB、服务端 33 MB） |

内容目录（`data/`、`assets/`，约 1.15 GB）两边相同。声音用 rodio 0.23（只开 `playback`、`mp3`、`wav`；里面的 Symphonia 是 MPL-2.0），按符号统计约 0.3 MB 代码。

### 测量

同一个存档、同一个角色，单机版，杭州城，窗口 1024×768，静音，每边多次取中位数。"进地图"是从启动程序到瓦片、物件、小地图都画出来；"登录界面"用新的空用户目录，到登录背景和面板两张图都画出来。帧时间用 [desktop-smoothness.md](../desktop-smoothness.md) 的办法：站 10 秒，在城里走 54 秒；"晚到"指超过 1.5 个刷新间隔的帧。Electron 用 `tools/perf/frame_pacing.mjs`，原生用 `XLQY_NATIVE_PERF_OUT` 的同一套阶段。

**macOS**（Apple M6 Mac mini，1080p 60 Hz）。这台机器同时在跑别人的 GPU 任务，时有时无，所以分成两种情况：

| | Electron | 原生 |
|---|---|---|
| 启动到登录界面（3 次） | 0.82 秒（0.72–0.96） | 0.47 秒（0.42–0.48） |
| 启动到进地图（5 次，热缓存） | 1.49 秒（1.22–1.55；第一次冷启动 3.8 秒） | 0.57 秒（0.44–0.70） |
| 游戏内存（physical footprint；Electron 是 6 个进程的和，不含服务端） | 1,236 MB（1,206–1,297） | 667 MB（642–763），其中显存类 269 MB |
| 本地服务端 | 403 MB（0.8.41） | 465 MB（试用版带的是更新的服务端） |
| 走路，没有别的 GPU 任务 | 60 帧，0 帧晚到 | 60 帧，1–3 帧晚到 |
| 走路，有别的 GPU 任务 | 47.5 帧，约 112 帧晚到，96 帧超过 50 毫秒，最长 184 毫秒 | 56–57 帧，126–180 帧晚到，19–28 帧超过 50 毫秒，最长 84 毫秒 |
| 最小化 | 没有量 | 每秒 24 次更新，不画、不出声 |

**Windows**（RTX 2060，1080p 60 Hz，机器空闲，各 3 次）：

| | Electron | 原生 |
|---|---|---|
| 启动到登录界面 | 2.65 秒（2.55–2.88） | 4.8 秒（4.71–4.81） |
| 启动到进地图 | 6.4 秒（5.6–6.6） | 5.45 秒（5.0–5.5） |
| 工作集（Electron 是 6 个进程的和，有重复计算） | 1,251 MB | 474 MB |
| 私有内存 | 1,152 MB | 745 MB |
| 专用显存 | 209 MB | 324 MB |
| 走路 | 56.3 帧（每帧 17.8 毫秒），2 帧晚到 | 60 帧，1 帧晚到（3 次里 1 次开头有一下 245 毫秒） |
| 最小化 | 没有量 | 每秒 25 次更新，间隔稳定 40 毫秒 |

两点要说明：

- **Windows 上当时的试用版画第一帧前要 3.7 秒**（macOS 0.2–0.3 秒），所以登录界面反而比 Electron 慢。原因是启动时在游戏线程上逐个检查资源表里的 24,053 个文件。3.0 已改：启动时只检查编号和路径的写法，文件在后台线程读到时才检查；缺文件、符号链接照样拒绝。
- **Windows 的显存多 55%**。方向和 [../native-desktop-client-experiment.md](../native-desktop-client-experiment.md) 相同，那里有原因和已经做过的削减。

### 3.0 高清版测量（2026-12-24）

3.0，高清图（`art=enlarged`，镜头 0.7 倍），2560×1440，单机版，骑着坐骑横穿杭州城来回。"慢帧"指间隔超过 25 毫秒的帧，来回共约 2,400 帧。

| | 原生 | Electron |
|---|---|---|
| Windows（RTX 2060）帧率 | 60 | 56 |
| Windows 慢帧 | 0–2（五轮里有两轮赶上机器忙，30 和 32） | 70–73 |
| Windows 私有内存 / 专用显存 | 1.24–1.44 GB / 760–952 MB | 2.2–2.5 GB / 682–784 MB |
| macOS（M 系列，别的程序占满 CPU）慢帧 | 0 | 1–2 |
| macOS 内存（footprint） | 1.4–1.6 GB | 2.5–2.7 GB |
| Linux ARM（Mali-G720）帧率 | 60，1 帧慢 | 约 17 |

窗口版（1024×768，高清图，Windows）：启动到登录画面画好 1.2 秒（4 次，1.18–1.21）；启动到进入地图 1.6 秒，瓦片、物件、小地图、人物都画出来 4.0 秒（2 次）；走 54 秒 60 帧，一次 0 帧慢，另一次 78 帧慢；最小化时每秒 25 次更新。Windows 上偶尔有一两分钟的慢帧，两种线程数都遇到过，原因没有查清，可能是那台机器上别的程序。

Linux ARM 上 Chromium 要经过 ANGLE，这条路本来就弱，那一行不能推到别的机器上。原生版在 Windows 上多用约 80–170 MB 显存。

### 中文输入：只有人能看的

测试（`screen_ui/ime/window_tests.rs`）用 winit 的 `Ime` 事件（`Enabled`、`Preedit`、`Commit`、`Disabled`）经过 bevy_egui 驱动真的取名输入框：拼音确认后得到选中的字；第二次输入接在后面；取消输入不改原来的字；点取名框时打开输入法，点账号框时不打开。下面这些测试看不到，要人在两台真机上用自带输入法和常见第三方输入法（搜狗、微信输入法）试：

- 候选框的位置和样子：要跟着光标，不能停在窗口角上或者被游戏画面盖住。
- 每个输入法怎样拆事件：有的在确认前多发一次空的 `Preedit`，有的把标点直接当 `Commit`，有的切中英文时发 `Disabled`。
- Windows 上输入中按回车、退格、方向键、Esc：应该给输入法，不能同时触发游戏的快捷键（发送聊天、关窗口）。
- 未确认文字的下划线位置：winit 给的光标位置按字节算，不是按字，所以中文时下划线可能偏；只影响样子，不影响输入的字。
- 窗口默认开成窗口模式（和 Electron 一样）；全屏下候选框是否还能显示也要看一眼。

### 到能替换 Electron 还差什么

按量估计，不是按时间：

| 事情 | 量 |
|---|---|
| 网页版和原生的收包代码合成一份（`runtime/inbox`） | 大：原生一侧约 1,000 行、网页一侧的收包部分要合并，两边都要重测 |
| 原生的自动测试：主要流程（登录、进图、走路、打怪、商店、摆摊、助手、断线重连）的脚本场景 | 大：约 1,500–2,500 行，加进 CI |
| 页面数据搬迁（导出版 + 读 LevelDB） | 中：约 400 行，加一个纯 Rust 的 LevelDB 读取库 |
| 错误报告（panic 写文件、下次启动发 Sentry、脱敏） | 中：约 300 行 |
| 读安装时转好的 XSF/XSM/XSB 包 | 中：网页版的读取代码大多可以共用 |
| 显卡兜底（DX12 → Vulkan → GL → WARP）和 `AdapterInfo` 上报 | 小到中 |
| Windows 启动慢（上面第一点）、exe 图标、版本号 | 小 |
| 启动器清单和 `native-beta` 通道 | 小：清单格式不变 |
| 远端资源的磁盘缓存 | 不做也行：桌面玩家都用启动器装好的内容 |

## 步骤

1. 本文和差距表。
2. `desktop-shell` crate 和客户端接线。
3. 声音和音乐。
4. 中文输入的测试。
5. macOS arm64、Windows x64 试用包。
6. 和 0.8.41 的 Electron 版对比测量。

之后才是：收包代码合并、数据搬迁、错误报告接上、自动测试、启动器换 egui。
