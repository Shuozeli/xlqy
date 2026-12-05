# 实验：原生桌面客户端能比 Electron 省多少内存

状态：实验（2026-12-05），没有改动发布的客户端。

## 问题

桌面版现在是 Electron 里跑 Bevy 的 WASM 客户端（`desktop/electron/`），再带一个本地服务端。最近有人用 Rust 把 VS Code 搬出 Electron：SideX 用 Tauri + 系统 WebView 跑 VS Code 的界面；Zed、Lapce 是不用 WebView 的原生编辑器。

我们想知道两件事：

- 去掉 Electron 能省多少内存；
- 原生客户端能不能在 Windows 上跑。

仙侣奇缘的 Bevy 客户端本来就能编成原生程序（`client/src/platform/native`，wgpu 渲染，没有 WebView）。所以这次直接测真东西：同一个客户端，Electron + WASM 对原生，服务端用同一个。

## 方法

两种客户端连同一个 0.8.26 服务端（`--desktop-local`），离线登录，进杭州城。等地图加载完、稳定 20 秒后，采 10 次，每次间隔 3 秒，取中位数。两边窗口都隐藏，渲染不停：

- Electron 用 `XLQY_HIDE_WINDOW=1`，`backgroundThrottling: false`；
- 原生用 `XLQY_NATIVE_E2E_*` 脚本场景，渲染到离屏目标。

| 平台 | 机器 | 指标 |
|---|---|---|
| macOS | Apple Silicon Mac | 每个进程的物理占用 `phys_footprint`（含压缩内存和 Metal 显存）和 RSS |
| Windows 11 | Ryzen 台式机，独立显卡 | 工作集、私有提交和每个进程的 GPU 显存（`\GPU Process Memory`），在登录的桌面会话里跑 |

- Electron：0.8.26 发布包（game build 39），macOS 用 app-only 包 + `--xlqy-content`，Windows 用启动器从发布站点装的 build 39。
- 原生：同一份源码（main，`cargo build --release -p xlqy-bevy`）。
- 服务端：两边是同一个二进制，单独列出，不算进客户端。

## 结果

只算客户端（不含服务端）：

| | Electron（WASM） | 原生 Bevy | 差别 |
|---|---|---|---|
| **macOS 物理占用** | 约 1.31 GB（主进程 52 MB + 渲染 626 MB + GPU 621 MB + 两个服务进程 16 MB） | 约 0.88 GB（峰值 1.18 GB） | 约 −33% |
| macOS RSS | 约 2.2 GB（五个进程，共享页重复计算） | 约 0.56 GB | |
| **Windows 工作集** | 约 1.42 GB（渲染 904 MB + GPU 273 MB + 主进程等 247 MB） | 约 0.60 GB | 约 −58% |
| Windows 私有提交 | 约 1.53 GB | 约 1.32 GB | 约 −14% |
| Windows 专用显存 | 约 330 MB（+148 MB 共享） | 约 800 MB（+139 MB 共享） | **约 +140%** |
| 进程数 | 5 | 1 | |
| 安装体积（不含游戏内容） | macOS 335 MB（其中 Electron 框架 252 MB），Windows 460 MB | 原生程序 macOS 74 MB、Windows 61 MB，再加服务端 34 MB | |

服务端两边一样：macOS 约 0.41 GB，Windows 约 0.39 GB。游戏内容（约 1 GB 资源）两边也一样。

## 结论

- **内存确实省**：系统内存方面，原生客户端在 Windows 上工作集少一半多，在 macOS 上物理占用少三分之一。省下的主要是 Chromium 的渲染进程和 GPU 进程，以及 WASM 线性内存加 JS 堆的双份开销。
- **显存反而多**：Windows 上原生客户端的专用显存是 Electron 的 2.4 倍。原生 Bevy 把加载过的纹理都留在显卡上，没有 Chromium GPU 进程那样的显存预算和回收。在显卡小的机器上，这一项可能抵消省下的内存，要先查清楚再谈切换。
- **Windows 能跑**：原生客户端在 Windows 上能编译，用 DX12 渲染，能注册、建角、进杭州城，服务端存档正常。安装体积也小很多：一个 61 MB 的 exe，Electron 版是 460 MB。
- Tauri（系统 WebView）这条路这次没测：它省的是安装体积，内存仍然要付一份浏览器引擎的钱，社区对它是否比 Electron 省内存也有争议。我们的客户端本来就能原生运行，更值得走原生。

## 发现的问题

- 原生的脚本场景只认 Unix socket（`XLQY_NATIVE_UNIX_SOCKET`），Windows 上没有，这次在测试机上临时加了"允许 127.0.0.1 的 WebSocket"才跑起来，改动没有提交。要在 Windows 上做原生 E2E，需要正式支持本机回环或命名管道。
- 原生场景在打开背包这一步超时：装备图标 `inventory.equip.0.icon` 一直是 Missing，网页版没有这个问题。
- Windows 版服务端在角色进入世界时，世界所有者的一次 tick 占用了 74–173 ms，掉了几帧（`owner held its state too long`）。两种客户端都会遇到，是服务端自己的问题。
- 往 Windows 机器传源码时，Windows 自带的 tar 按 GBK 解码普通 ustar 文件名，短的中文路径（例如 `data/skills/释家`）会变成乱码。先用 `bsdtar --format pax` 重新打包，文件名用 UTF-8 头，就不会有这个问题。

## 如果继续

1. 查原生显存：看哪些纹理常驻、有没有释放，加显存预算和回收，或者用压缩纹理格式。
2. 补齐原生差距：背包装备图标；E2E 支持 Windows 的本机连接。
3. 做一个原生桌面包：启动器拉起原生客户端和服务端，或者把服务端放进同一个进程，对比启动时间和长时间运行的内存。
4. 用同样的方法在更小的机器上复测，例如集成显卡、8 GB 内存的笔记本。
