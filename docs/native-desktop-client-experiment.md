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
- **显存反而多**：Windows 上原生客户端的专用显存是 Electron 的 2.4 倍。在显卡小的机器上，这一项可能抵消省下的内存。原因和改法见下一节"显存去哪了"。
- **Windows 能跑**：原生客户端在 Windows 上能编译，用 DX12 渲染，能注册、建角、进杭州城，服务端存档正常。安装体积也小很多：一个 61 MB 的 exe，Electron 版是 460 MB。
- Tauri（系统 WebView）这条路这次没测：它省的是安装体积，内存仍然要付一份浏览器引擎的钱，社区对它是否比 Electron 省内存也有争议。我们的客户端本来就能原生运行，更值得走原生。

## 显存去哪了

### 方法

- 给原生客户端加了一个测试用的纹理报告：设 `XLQY_NATIVE_TEXTURE_REPORT=<文件>` 后，每 2 秒记一行，内容是每张图片在显卡上的大小（按目录分组）和 egui 的纹理总量。代码在原型分支 `exp/native-vram`，没有合进 main。
- macOS 上，进程 footprint 里的 "Owned physical footprint (unmapped) (graphics)" 就是 Metal 分配的显存。Windows 上和前面一样看 `\GPU Process Memory`。
- 场景同上：新建 1 级角色进杭州城。

### 纹理花在哪（macOS，杭州城）

| 来源 | 纹理数 | 显存 | 说明 |
|---|---|---|---|
| 技能特效帧 | 347 | 185 MB | 进图时预载快捷栏技能的整套特效（`preload/skill_effects.rs`，预算 256 MB），常见一帧 660×480 |
| 本地角色动作帧 | 507 | 156 MB | 预热站立、跑、施法、两种攻击、跳跃，8 个方向（`preload/player_frames.rs`，上限 480 帧），每帧 320×240 |
| 地图物件 | 267 | 139 MB | 树、城墙、房子，每个动画帧一张整图。一棵樟树 8 帧 800×800，就是 21 MB |
| NPC 动作帧 | 200 | 61 MB | |
| 其他生成的图 | 250 | 20 MB | |
| egui 界面 | 244 | 16 MB | |

纹理合计约 561 MB，全是未压缩的 RGBA8，没有 mipmap。Metal 实际占用 631 MB，多出来的是渲染目标等。

这些图大部分是透明的。按可见像素的外接矩形算：

| 来源 | 现在 | 裁掉透明边以后 |
|---|---|---|
| 技能特效帧 | 185 MB | 37 MB（原型实测 35 MB） |
| 本地角色动作帧 | 156 MB | 8 MB（估算，人物只占画布约 5%） |
| NPC 动作帧 | 46 MB | 2 MB（估算） |
| 地图物件 | 139 MB | 约 80 MB（估算） |

全部裁掉，纹理可以从约 561 MB 降到约 150 MB。

### 原型

原型分支上做了两件事：

1. **只裁技能特效帧**：上传显卡前，把帧裁到可见像素，四周留 1 像素透明边，这样双线性过滤下边缘和原来一样。绘制时用原画布大小和中心点换算出新的尺寸和锚点（`vfx/trim.rs`，有单元测试）。
2. **小内存块**：设 `XLQY_NATIVE_MEMORY_HINTS=memory` 后，wgpu 按 8–64 MB 的块分配显存，默认是 128–256 MB。

| | macOS 显存（Metal） | Windows 专用显存 | Windows 私有提交 |
|---|---|---|---|
| 原来 | 631 MB | 801 MB | 1321 MB |
| 裁特效帧 | 470 MB | 802 MB | 1334 MB |
| 小内存块 | 470 MB（裁过的版本，没有变化） | 729 MB | 1191 MB |
| 裁特效帧 + 小内存块 | 470 MB | **539 MB** | 1011 MB |

- macOS 的 Metal 给每张纹理单独分配显存，裁掉多少就省多少。小内存块对它没有影响。
- Windows 的 DX12 后端（gpu-allocator）向显卡要大块内存，再在块里分给纹理。只裁特效帧时，纹理少了 150 MB，但大块没有还回去，专用显存不变。换成小内存块，裁剪省下的才真正还给显卡。两样一起，专用显存从 801 MB 降到 539 MB（−33%），私有提交少了约 300 MB。
- 对照 Electron：专用 330 MB 加共享 148 MB。原生现在是专用 539 MB 加共享 83 MB，专用显存仍多，两项加起来的差距从约 460 MB 缩到约 140 MB。
- 特效裁剪没有在画面上验证过：脚本场景里不放技能。单元测试只验证了位置换算。

### 小结

- 原生客户端显存多，不是"原生"本身的代价，主要有两个原因：
  - 纹理是透明边很大的整张画布，而且整套预载；
  - Windows 上 wgpu 默认按大块分配。
- 最省事的一步是小内存块，只改一行配置。在 Windows 上它本身省 70 MB，它还让裁剪省下的显存真正还给显卡。
- 收益最大的一步是裁透明边。特效、角色、NPC、地图物件都裁，纹理估计从 561 MB 降到 150 MB。网页版用同一套渲染代码，也会受益。
- 压缩纹理（BC7/ASTC）还能再省到四分之一，但要在打包时转码，像素画的边缘有损，暂不建议。

## 发现的问题

- 原生的脚本场景只认 Unix socket（`XLQY_NATIVE_UNIX_SOCKET`），Windows 上没有，这次在测试机上临时加了"允许 127.0.0.1 的 WebSocket"才跑起来，改动没有提交。要在 Windows 上做原生 E2E，需要正式支持本机回环或命名管道。
- 原生场景在打开背包这一步超时：装备图标 `inventory.equip.0.icon` 一直是 Missing，网页版没有这个问题。
- Windows 版服务端在角色进入世界时，世界所有者的一次 tick 占用了 74–173 ms，掉了几帧（`owner held its state too long`）。两种客户端都会遇到，是服务端自己的问题。
- 往 Windows 机器传源码时，Windows 自带的 tar 按 GBK 解码普通 ustar 文件名，短的中文路径（例如 `data/skills/释家`）会变成乱码。先用 `bsdtar --format pax` 重新打包，文件名用 UTF-8 头，就不会有这个问题。

## 如果继续

1. 省显存：已做成正式功能，见 [design/original-image-pipeline.md](design/original-image-pipeline.md)。
   - 按原版的办法，每帧只留可见部分，绘制时按偏移放；
   - 通用图片缓存按字节做 LRU；
   - Windows 用小内存块。
   - 结果：Windows 专用显存 801 → 345 MB，macOS 显存 631 → 236 MB。
2. 补齐原生差距：背包装备图标；E2E 支持 Windows 的本机连接。
3. 做一个原生桌面包：启动器拉起原生客户端和服务端，或者把服务端放进同一个进程，对比启动时间和长时间运行的内存。
4. 用同样的方法在更小的机器上复测，例如集成显卡、8 GB 内存的笔记本。
