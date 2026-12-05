# 服务端引擎化：从仙侣奇缘服务端拆出通用 2D MMO 框架

状态：进行中（2026-12-02 开始）。用户要求：「我们能不能重构一下服务端，变得更通用一点，eventually 我们想做一个 game framework 出来」「写一下 doc，开始完整拆」。

2026-12-02 修订：调研 11 个开源服务端（摘要见 [engine-prior-art.md](engine-prior-art.md)）之后，状态归属从"会话 actor 持有自己的玩家"改为"每张地图一个串行所有者，会话任务只管连接"。改动集中在 §4.1–§4.5、新增的 §4.9–§4.10 和第 2、3 阶段；2e 并入 3a。

本文是这次重构的唯一设计依据。它接替 [server-modularization-design.md](../server-modularization-design.md) 的第 2–6 阶段：那份文档的状态归属和事务顺序规则保留，拆分的目标从"拆小文件"改为"拆出引擎"。

## 1. 目标与非目标

**目标**

1. 把服务端分成两层：通用的**引擎**（`server/engine/*`）和仙侣奇缘的**游戏层**（现在的 `crates/server`）。引擎不认识任何仙侣奇缘的类型。
2. 引擎的定位是"2D 大地图、持久世界的 MMO 服务端框架"：账号与会话、断线托管、2D 网格地图与 AOI、确定性时钟、版本化存档、二进制协议、可并行的测试工具。
3. 仓库里有第二个游戏（`server/examples/demo-game`），只依赖引擎，进 CI。它编译通过、测试通过，才算引擎 API 真的通用。
4. 每一步都能单独发版：服务端测试和真服务器 E2E 保持全绿，线上行为不变。

**非目标**

- 不做"任何游戏都能套"的万能引擎（3D、物理、帧同步对战不在范围内）。
- 不重写玩法。任务 IR、助手、战斗公式、物品、宠物、帮派都留在游戏层，只改它们和引擎之间的接口。
- 不为行数拆文件。文件变小是依赖理顺后的结果，不是目标。
- 这一轮不引入 ECS（见 §4.8）。
- 不做 BigWorld 式的无缝分 cell 和 ghost 实体：地图实例是不拆分、运行中不迁移的最小单位（KBEngine 也没做这一块）。
- 在 demo 游戏跑通之前，不承诺 API 稳定，不发布 crate。

## 2. 现状（2026-12-02，main `99ac7b3`）

- `crates/server/src` 非测试代码 18.3 万行，其中已经干净可复用的约 2 万行：传输 4.1k、2D 地图与移动 4.8k、存储 3.2k、快照同步 3.0k、测试世界 3.1k、时钟与 tick 1.1k。
- `session`（4.5 万行）和 `world`（2.1 万行）里混着引擎逻辑：登录、重连、顶号、断线托管、AOI、实体表、tick。
- 三个巨型文件：`task_ir.rs` 3.2 万行、`session.rs` 2.5 万行、`world.rs` 1.4 万行。

卡住复用的是依赖方向：

| 位置 | 问题 |
|---|---|
| `ws.rs` + `ws/` | 44 处直接调用 `crate::session::`，直接匹配 108 种 `C2sMsg`，直接用 `PlayerState` |
| `db/` | 69 处 `PlayerState`：存档格式绑在仙侣奇缘的玩家结构上 |
| `passability` / `movement` | 49 处 `PlayerState`：通行和移动校验绑在玩家类型上 |
| `snapshot/` | 依赖 `skills`、`items`、`task_ir` |
| `world` → `session` | 18 处反向调用 |
| `World` | 58 个字段，把只读目录、活状态、每会话 8 对收发通道放在同一把 `tokio::Mutex` 下 |
| 进程级 `OnceLock` | 约 8 个目录（坐骑渲染、宠物坐骑规则、任务标记、精灵、目标、AFK 显示、地图传送……），启动后无法替换、测试无法隔离 |

另有两处已确认的锁风险，在第 0 阶段修掉：

1. 断线保存 `save_connected_player_on_disconnect`（`session/lifecycle.rs`）拿着 `&mut World`，在全局锁内同步写 SQLite（busy_timeout 最长 10 秒）。
2. 登录路径在 async 任务里直接跑 argon2 和 SQLite（全代码 59 处同步 `db::` 调用，只有 8 处 `spawn_blocking`）。

### 2.1 通用与游戏的划分（2026-12-04，main `904b4d2`）

用户要求：「梳理一下拆的游戏引擎到底拆成啥样了？哪些东西是真正通用的？哪些东西是我们的游戏逻辑？」「把这些都记一下我们开始一点一点写」。

拆出来的只是底座：`server/engine/*` 共 4 个 crate、2,772 行，约占服务端（`crates/server` 约 27 万行，含测试）的 1%。它们不认识仙侣奇缘：边界检查在 CI 里运行，demo-grid 只用它们就跑通登录、聊天、移动和存档。MMO 服务端最核心的通用部分还在游戏层里：世界状态归谁、视野同步、登录与顶号、命令分派、协议外壳。

**已经通用（在引擎里）**

| crate | 行数 | 内容 |
|---|---|---|
| `engine-clock` | 445 | 可控模拟时钟（测试可暂停、快进）；固定帧节拍，落后超过上限就丢帧 |
| `engine-net` | 915 | WebSocket 连接管道（逐帧读写、礼貌关闭）、链路存活、按带宽算的写超时、断线原因、Origin 白名单、no-JSON 服务契约 |
| `engine-persist` | 604 | SQLite（WAL、权限、有序迁移）、Argon2 密码哈希、resume token |
| `engine-session` | 808 | 一个在线玩家的事件循环：固定优先级（顶号 > 客户端帧 > 会话信箱 > 地图事件 > 游戏计时器 > 空闲 > 心跳），游戏实现 `SessionHandler`，处理函数只往类型化 `Outbox` 里放消息 |

**引擎里残留的仙侣奇缘假设**（第 1b 阶段清掉）

| 位置 | 假设 | 改法 |
|---|---|---|
| `engine_clock::pacing::FRAME` | 帧长写死 40 ms（原版每秒 25 帧） | 帧长和最大落后量由游戏传入 |
| `engine_persist::password::Check::LegacyMatch` | 兼容"加哈希之前的明文行"，这是仙侣奇缘的账号历史 | 引擎只认 Argon2，明文兼容移到游戏层 |
| `engine_net` 的常数 | 单条消息 32 KB、写超时的基数和带宽下限、心跳间隔 | 保留为默认值，由游戏的配置覆盖 |
| `engine_session` 的地图事件源 | 每个玩家订阅所在地图的广播通道 | 2026-12-04 改成游戏自选的 `SessionHandler::MapEvents: EventSource`（仙侣奇缘仍用广播订阅，demo-grid 用 `NoEvents`）；仙侣奇缘在第 3c 阶段换成 AOI 投递 |

no-JSON 服务契约是项目规则（根目录 `AGENTS.md`），也是引擎对外的承诺，保留在引擎里。

**本该通用、还在游戏层里**（按阶段迁出）

| 内容 | 现在的位置 | 阶段 |
|---|---|---|
| 世界状态：`World` 58 个字段（地图、NPC、在线玩家、目录）在一把 `Arc<Mutex<World>>` 后面；世界节拍循环 | `world.rs` | 3a、3b |
| 玩家之间的消息：每个会话 7 条按业务分的通道（NPC 命中、战斗奖励、摆摊、金币更新、远程召回、好友列表、会话消息） | `session.rs` | 3a |
| 效果与广播：`WorldMutationPublication` 8 种发布；`Send` / `Broadcast` / `Persist` 效果未做 | `session.rs` | 2b |
| 命令分派：108 种 `C2sMsg` 在 `handle_authenticated_input`（1,111 行）里逐个匹配，没有登记会话阶段和执行域 | `session.rs` | 2c |
| 账号生命周期：登录、选角、顶号、断线重连、离线托管、断线保存 | `ws.rs`、`session/` | 2d、3a |
| 视野与同步：`SessionVisibility`、每张地图一个容量 4,096 的广播通道、世界快照编码 | `world.rs`、`snapshot.rs` | 3c |
| 通用协议消息：握手、登录、resume、心跳、延迟探测混在 25 个游戏 `.fbs` 里 | `schema/protocol/` | 4 |
| 格子碰撞与移动校验（机制通用；原版 `KsMapObst` 格式和 64×32 的格子尺寸属于游戏） | `passability.rs`、`movement` | 3c |
| 版本化存档信封（`PlayerState` 快照和它的版本历史） | `db/` | 3a 之后，配合 `G::Player` |
| 客户端的连接、重连、快照应用、移动预测 | `client/crates/{core,wire,movement}` | 6 |

**仙侣奇缘的游戏逻辑**（永远留在游戏层）

- 战斗、技能（飞行物、爆炸判定）、NPC AI、PK 规则。
- 任务 IR（`task_ir`，约 3.7 万行，原版脚本编译而来）、剧情与活动脚本。
- 助手与托管（`assistant`，约 1.9 万行）。
- 物品、装备强化 / 镶嵌 / 锻造、宠物、坐骑、召唤。
- 帮派、队伍、好友、交易、摆摊、商店、邮箱、福利、挂机、副本、掉落与奖励。
- `data/` 下的全部数据目录，原版美术（不进 git）。
- 协议里的业务消息：108 种 `C2sMsg`、82 种 `S2cMsg`。
- Bevy 客户端、手机端、网页轻客户端。启动器与分发的机制通用，但按 §3.2 留在仙侣奇缘仓库。

**先后顺序**：先做第 1b 阶段（小，能马上让引擎干净），再补完 2b 的效果，然后 2c 命令注册表、2d 生命周期，再进第 3 阶段。决定引擎能不能给别的游戏用的是 2c、3a/3b 和 3c。

### 2.2 当天收尾时的现状（2026-12-04 晚）

用户目标：「properly 分割游戏引擎和游戏逻辑」。这一天合并了 #22–#35，#36 进行中。引擎从 4 个 crate、2,772 行变成 5 个 crate、约 5,000 行（含测试），仍然不认识仙侣奇缘；demo-grid（约 950 行）只用引擎就能跑。

| crate | 行数 | 现在负责 |
|---|---|---|
| `engine-clock` | 488 | 模拟时钟；`Pacing`（帧长和最大落后量由游戏给出） |
| `engine-net` | 1,164 | WebSocket 入口 `endpoint`（准入、上限、链路、独立任务、礼貌关闭）、连接管道、可配置的链路上限 `Limits`、Origin 白名单、断线原因、no-JSON 契约 |
| `engine-persist` | 1,051 | SQLite 与迁移、只认 Argon2 的密码、resume token、后写缓冲 `write_behind`、存盘线程 `writer` |
| `engine-session` | 1,745 | 在线事件循环 `drive` 与类型化 `Outbox`、命令表 `commands`（阶段、执行域、闸门）、登录与选角循环 `lobby`、账号级在线表 `online`、顶号与升级 `takeover`、停机信号 `shutdown` |
| `engine-host` | 513 | 状态所有者 `Owner`（串行任务、有界队列、按键加闸、帧 tick、统计）——#36 |
| `engine-space` | 约 550 | 谁看得见谁：网格格子、视野矩形、每个观察者的已知集合；进入、移动、离开返回要发的"出现 / 消失 / 移动"——第 3c 阶段 |
| `engine-sync` | 约 220 | 客户端知道什么：每个客户端的已知集合 `Known<K>`（介绍一次、只忘已知的、整体刷新给出差异，按键排序）——第 3c 阶段 |
| `engine-wire` | 约 640 | 引擎信封 `engine.fbs`（`envelope`）、每条连接的协议 `protocol`（子协议协商、按第一帧判断、拆包装包）和客户端链路 `link`（重组服务端分段发送的帧、拆信封、回 ping、坏流断开）；只依赖 `flatbuffers`，服务端和客户端（原生、WASM）共用——第 4、6 阶段 |

仙侣奇缘这边的变化：只读目录进 `GameData`（不在锁里也能读），每个角色一个类型化邮箱（`mailboxes`），在线存盘不再阻塞异步线程，登录、选角、WebSocket 入口、顶号、停机都跑在引擎上。

**还没做的，以及为什么不是一个个小 PR：**

1. **第 3a 阶段（世界归一个所有者）**是一次协调好的改写，不是能拆成行为不变小步的迁移：在线处理函数今天在等世界锁之外还等存盘（事务提交）和别的玩家的会话（9 处带超时的等待、20 个 oneshot），玩家状态有两份（约 127 处手动同步）。要一起改成：处理函数变成所有者里的同步任务；提交变成存盘请求，用 `engine-host` 的按键闸门暂停提交中的玩家；跨玩家流程变成所有者内部的一次修改；`World.online` 成为唯一一份玩家。引擎部分（`Owner`、`writer`、邮箱的 `storage` 通道）已经就位。
2. **第 3b / 3c 阶段（每张地图一个所有者、AOI 同步）**在 3a 之后。视野规则和原版强绑定（队伍远距引入、按客户端摄像机钳制的方框），引擎要做成"游戏给规则、引擎做已知集合比对"的框架。
3. **第 4 阶段（引擎协议层）**会改线上的帧格式，网页版、桌面版、手机端要同一个版本一起更新。
4. **第 7 阶段（引擎独立仓库）**要在 Shuozeli 下新建公开仓库，需要用户点头（2026-12-05 已同意，名字由我定；不发布到 crates.io）。
5. 小项：阶段不对的命令断开连接（2c-2；审计已找到并修掉 `RevokeResume` 的问题，其余客户端发送点要再查一遍）、进程级 `OnceLock` 目录并入 `GameData`。

## 3. 目标分层

```
server/
  engine/                      通用引擎（不认识仙侣奇缘）
    clock/      engine-clock      确定性时钟、tick 节拍（帧 / 秒 / 分钟）
    net/        engine-net        二进制帧、心跳与链路存活、延迟探测、断线原因、
                                  Origin 白名单、no-JSON 服务契约、优雅停机
    persist/    engine-persist    SQLite（WAL、busy timeout、0600 文件、版本化迁移）、
                                  版本化存档信封、账号与密码哈希、resume token、
                                  单写线程批量提交、只读加载连接、每角色待写表
    wire/       engine-wire       引擎信封（engine.fbs）和每条连接的协议；不依赖运行时，
                                  客户端也用
    host/       engine-host       串行所有者执行器（地图任务、realm 任务）：有界命令
                                  队列、所有者之间的消息、地图切换交接、类型化效果的
                                  执行、tick 统计与卡死看门狗
    space/      engine-space      2D 网格地图、通行与陷阱、移动校验、传送点、
                                  实体表、AOI 格子与已知集合
    sync/       engine-sync       按字段复制标记的快照和增量编码（每格编码一次）
    session/    engine-session    连接任务：帧驱动、登录 / resume / 顶号握手、
                                  命令注册与分派、有界出站队列与编码、玩家的稳定地址
    content/    engine-content    数据目录的加载、fail-closed 校验、hash、
                                  导出给客户端；发送边界的多语言
    testkit/    engine-testkit    受控时钟驱动、进程内时间线测试、真服务器 E2E 工具
    engine/     engine            门面：Game trait、run_server::<G>()
  crates/
    server/     xlqy3-server      仙侣奇缘游戏层 + 二进制 `server`
    shared/     xlqy3-shared      仙侣奇缘协议与共享类型（第 4 阶段拆出引擎协议）
    test-world/ xlqy3-test-world  仙侣奇缘声明式测试世界
    e2e/        xlqy3-e2e         协议级 mock 服务器测试
  examples/
    demo-game/                 第二个游戏：一张地图、移动、聊天、一种战斗
```

**依赖方向（硬规则）**

1. `engine/*` 不依赖 `crates/*`，也不依赖任何仙侣奇缘的类型、数据文件或协议。CI 里用一个检查脚本（第 1 阶段加）扫描 `engine/` 的 `Cargo.toml` 和源码，发现 `xlqy` 字样或 `crates/` 路径依赖就失败。
2. 引擎 crate 之间单向：`clock` ← `net` / `persist` / `space` ← `sync` / `host` / `session` ← `engine`；`content` 和 `testkit` 只依赖下层。
3. 游戏层通过 `Game` trait 和注册接口接入，引擎永远不回调游戏的具体模块。
4. 引擎 crate 在定名之前一律 `publish = false`，crate 名用中性的 `engine-*` 前缀；对外名字在第 7 阶段定。

### 3.1 各端现状（2026-12-02）

所有端都通过 WebSocket 上的二进制 FlatBuffers 和同一个服务端通信。同一个服务端程序既跑线上，也在桌面版里本机单机跑。行数是粗略统计，含测试。

| 部分 | 目录 | 内容 | 约行数 |
|---|---|---|---|
| 协议 | `schema/` | 游戏协议 `protocol/*.fbs`（25 个）、`dist.fbs`、`map.fbs`；编译器 flatbuffers-rs 是独立仓库 | — |
| 引擎 | `server/engine/*` | clock、net、persist、session | 0.3 万 |
| 游戏层 | `server/crates/server` | 仙侣奇缘的玩法、会话和世界 | 27 万 |
| 共享类型 | `server/crates/shared` | 仙侣奇缘协议与共享类型 | 3 万 |
| 服务端测试 | `server/crates/test-world`、`e2e` | 声明式测试世界、协议级测试 | 0.9 万 |
| demo 游戏 | `server/examples/demo-game` | demo-grid，只依赖引擎 | 0.1 万 |
| 客户端共享 | `client/crates/{core,wire,app,movement,testkit}` | 不带渲染的状态与归约、协议编解码、移动预测 | 8.6 万 |
| WASM 桥 | `client/crates/web-facade` | 给网页轻客户端和手机端用 | 1.6 万 |
| 图形客户端 | `client/src` | Bevy：网页完整版和桌面版 | 11.6 万 |
| 桌面壳 | `desktop/electron` | Electron，可在本机起服务端单机玩 | 0.5 万 |
| 手机端 | `mobile/` | Preact + WebGL2 + web-facade，带 Android 壳 | 1.9 万 |
| 网页轻客户端 | `web-companion/` | React + Mantine | 0.6 万 |
| 启动器与分发 | `launcher/`、`dist/` | Tauri 启动器，Ed25519 签名的差分更新 | 2 万 |
| 其他 | `site/`、`ops/`、`tools/`、`data/` | 官网、部署示例、构建与审计脚本、游戏数据；原版美术 `assets/` 不进 git | — |

### 3.2 拆成两个仓库

第 7 阶段把引擎拆成独立仓库，仙侣奇缘仓库依赖它。

2026-12-05 完成：引擎仓库是 [Shuozeli/realmkit](https://github.com/Shuozeli/realmkit)（服务端的 8 个 `engine-*` crate 和 demo-grid，带它们在仙侣奇缘仓库里的提交历史）。引擎的文档在那边重新用英文写（README、architecture、design、codelabs、tasks），本文留在仙侣奇缘仓库，作为迁移记录。仙侣奇缘的服务端和三个客户端都按同一个 git 提交依赖它（`tools/check_engine_boundary.py` 检查都从 realmkit 来、提交一致），引擎的 no-JSON 规则和边界由它自己的 CI 检查。crate 名暂时还是 `engine-*`，改名是引擎仓库的待办。

**引擎仓库**

- 服务端的 `engine-*`：现在 4 个，加上计划中的 host、space、sync、content、testkit 和门面 `engine`。
- 第 4 阶段的 `engine.fbs`：握手、登录、resume、心跳、延迟探测、移动、快照、断线原因和 `GameMessage`。现在的 `resume.fbs`、`latency.fbs` 以及 `snapshot`、`movement` 里的通用部分搬过去。
- demo-grid 和它的最小网页客户端。
- 客户端 SDK（第 6 阶段）：从 `client/crates` 的 `wire`、`core` 里分出连接、重连、快照应用这些通用部分。
- 引擎边界检查和 no-JSON 规则跟着引擎走。
- 本文的引擎部分（§3、§4）和 [engine-prior-art.md](engine-prior-art.md)；迁移记录（§6、§8、§9）留在仙侣奇缘仓库。

**仙侣奇缘仓库**：其余全部，包括游戏层、`shared`、`data/`、游戏协议、Bevy 客户端、手机端、网页轻客户端、桌面壳、启动器与分发、官网、ops 和工具。

**启动器与分发留在仙侣奇缘仓库。** 它们的机制是通用的，只有约 7 个文件带仙侣奇缘的名字、界面文字和路径。但引擎的定位是 MMO 服务端框架（§1），启动器属于产品层的基础设施，还绑着签名密钥和 CDN 布局。有第二个游戏要用时，再单独抽一个仓库。

**时机：第 4 阶段完成后就拆服务端引擎，不等第 6 阶段。**

- 第 3a–3c 阶段之前，引擎接口几乎每个 PR 都在变。拆开后每次改动都要两个仓库各开一个 PR、再升版本；在同一个仓库里，边界检查已经保证引擎不认识仙侣奇缘。
- 第 4 阶段之后，状态已经归所有者，`Game` trait 基本稳定，引擎有了自己的协议，demo-grid 和仙侣奇缘都只通过公开接口接入。
- 客户端 SDK（第 6 阶段）在拆出来的引擎仓库里做。

**做法**

1. 拆仓时定仓库名；crate 名在发布前定，在那之前保持 `publish = false`。
2. 用 `git filter-repo` 带历史搬出 `server/engine/`、`server/examples/demo-game/`、`tools/check_engine_boundary.py` 和引擎文档，仓库放在 Shuozeli 组织下，公开。
3. 仙侣奇缘按 git tag 依赖引擎 crate。改引擎时先在引擎仓库合并、打 tag，再在仙侣奇缘仓库升级；两边的 CI 各自跑全量测试。
4. 定名发布 crate 后，改为按版本依赖。

## 4. 核心抽象

### 4.1 `Game` trait

```rust
pub trait Game: Send + Sync + Sized + 'static {
    /// 存档里的角色（版本化信封里的 payload）。字段带复制标记（§4.5）。
    type Player: Serialize + DeserializeOwned + Send;
    /// 从游戏消息解码出的命令；注册表登记它的会话阶段和执行域（第 2c 阶段）。
    type Command: Send;
    /// 发给某个玩家的事件（取代 World 里的 8 对 sender/receiver）。
    type Event: Send;
    /// 一张地图实例上的游戏活状态（摆摊、地面物品、副本进度……）。
    type MapState: Send;
    /// 跨地图的游戏活状态（帮派、队伍、好友、名字表、世界聊天……）。
    type RealmState: Send;
    /// 只读数据目录。
    type Data: Send + Sync;

    const SAVE_FORMAT: &'static str;
    const SAVE_VERSION: u32;
    /// 旧版本存档升级；未知版本必须报错（fail closed）。
    fn migrate_save(version: u32, save: &mut serde_json::Value) -> Result<()>;

    fn decode_command(kind: u16, payload: &[u8]) -> Result<Self::Command>;
    // 处理函数都是同步的：需要 I/O 就发效果，结果作为事件回来。
    fn handle_map(ctx: &mut MapCtx<'_, Self>, player: PlayerId, command: Self::Command) -> Result<()>;
    fn handle_realm(ctx: &mut RealmCtx<'_, Self>, player: PlayerId, command: Self::Command) -> Result<()>;
    fn on_tick(ctx: &mut MapCtx<'_, Self>, tick: Tick);
    fn on_event(ctx: &mut MapCtx<'_, Self>, player: PlayerId, event: Self::Event) -> Result<()>;

    // 生命周期：引擎负责机制，游戏决定策略。
    /// 同一角色再次登录时：Accept（顶号）、Reject，或 WaitForDestroy（有上限的等待）。
    fn admit(attempt: &LoginAttempt, resident: Option<&Self::Player>) -> Admission;
    fn on_enter_map(ctx: &mut MapCtx<'_, Self>, player: PlayerId);
    fn on_leave_map(ctx: &mut MapCtx<'_, Self>, player: PlayerId);
    fn on_transfer_failed(ctx: &mut MapCtx<'_, Self>, player: PlayerId, reason: TransferRefusal);
    /// 连接分离：玩家留在地图上（断线托管），见 §4.3。
    fn on_detach(ctx: &mut MapCtx<'_, Self>, player: PlayerId);
    fn on_enter_view(_ctx: &mut MapCtx<'_, Self>, _watcher: EntityId, _entity: EntityId) {}
    fn on_leave_view(_ctx: &mut MapCtx<'_, Self>, _watcher: EntityId, _entity: EntityId) {}
    fn before_save(_player: &mut Self::Player) {}
    fn on_map_init(_ctx: &mut MapCtx<'_, Self>) {}
    fn on_shutdown(_ctx: &mut MapCtx<'_, Self>, _stage: ShutdownStage) {}
}
```

`MapCtx` 给出：本地图的实体、网格和 AOI，这张地图上所有玩家的 `Player`（按 `PlayerId` 取，可写），`G::MapState`（可写），`Data`（只读），时钟，以及一个**效果队列**。`RealmCtx` 只给 `G::RealmState`、`Data` 和效果队列，看不到任何地图。上下文的类型就说明处理函数在哪里运行（TrinityCore 的教训：哪个钩子在哪个线程跑必须一眼可见）。处理函数不直接写网络帧，也不直接写盘。

### 4.2 类型化效果

```rust
pub enum Effect<G: Game> {
    Reply(OutMessage),                                    // 立即回给发命令的玩家
    Send { to: PlayerId, message: OutMessage },           // 本次处理结束后投递
    Broadcast { scope: Scope, message: OutMessage },      // Aoi / Map / Party / Realm，tick 刷新时投递
    Event { to: PlayerId, event: G::Event },              // 经玩家的会话转到它当前所在的所有者
    Transfer { player: PlayerId, to: MapId, at: Position }, // 地图切换交接（§4.4）
    Persist(PersistRequest),                              // 交给写盘线程；可要求写成功后才回复
}
```

效果的规则（Veloren、Nakama、TrinityCore）：

1. 目标写 id，执行效果时才解析；处理函数不跨效果持有别的玩家的引用。
2. 执行效果时产生的新效果排到下一轮，不递归。
3. 投递时机是显式的：`Reply` 立即；`Broadcast` 和状态同步在 tick 刷新；出生帧总在引用它的事件之前。
4. 经济操作的 `Persist` 可以要求"写成功才回复"，写盘结果作为事件回到所有者。处理函数里不等待别的玩家或别的所有者。

一条命令的事务顺序：

1. 所有者任务调用处理函数 → 修改自己的状态、收集效果。所有者独占它的状态，没有锁。
2. 所有者把 `Persist` 交给写盘线程，把消息放进相关会话的有界出站队列，把事件发给其他所有者。
3. 会话任务负责编码、逐帧多语言和写到连接上（各会话并行，不占所有者的时间）。

这样第 0 阶段修的"锁内写盘"从结构上消失，处理函数也能脱离网络单测：给一个状态、喂一串命令、检查状态和效果。时间线测试（受控时钟 + 命令序列 → 期望状态）就是这个能力的直接应用，而且每个测试有自己的世界，可以随便并行。

### 4.3 连接任务与玩家的所有者

（2026-12-02 修订。原方案是"会话 actor 持有本玩家的 `Player`，是它唯一的写者，世界里放一份公开投影"。调研的 11 个开源服务端没有一个在每连接任务里跑游戏逻辑；原方案会让每次交易变成两个会话互相等待，还要手工同步一份公开投影。见 [engine-prior-art.md](engine-prior-art.md)。）

每个连接一个**会话任务**，只做连接的事：帧和链路存活、解码与限速、登录 / resume / 顶号握手、墙钟计时（心跳、空闲）、有界出站队列、编码和逐帧多语言。它也是玩家的**稳定地址**：发给某个玩家的事件先到会话，会话转给玩家当前所在的所有者；地图切换期间先缓存，交接完成后再转（BigWorld 的 base 转发给 cell、TrinityCore 的 `STATUS_TRANSFER`）。

玩家的 `Player` 只有一份，由玩家所在的**地图所有者**持有（第 3b 阶段之前是唯一的世界所有者任务）。会话只持有 `PlayerId` 和路由句柄。这消除 `World.online` 和会话本地两份 `PlayerState`、111 处手动同步的问题。由此：

- **顶号**：角色还在地图上时，引擎把它重新绑定到新连接，用带原因码的断线帧踢掉旧连接，再给新连接发一份完整快照；不读档，也不等保存（KBEngine、AzerothCore）。接受、拒绝还是等待由游戏的 `admit` 决定。
- **断线**：断线只是"连接分离"，玩家留在地图上并开始宽限计时。断线托管就是一个没有连接的常驻玩家，不需要单独的托管 actor（AzerothCore 的离线会话）。宽限或托管结束才真正下线：写盘，从地图移除。
- **只在必要时等存档**：角色已经不在地图上、但还有一次保存没写完时，新登录才等；等待看"每角色待写表 + 完成序号"，不看某个会话的收尾（Veloren 留下的竞争就在这里）。
- 按模拟时钟走的游戏计时器（普攻、技能、效果 tick）跟着玩家进所有者，成为实体计时器；会话驱动器里只留墙钟计时。

### 4.4 状态所有者

现在的 `World` 按所有者拆开：

| 块 | 内容 | 所有者 |
|---|---|---|
| 地图实例 | 网格、实体、AOI、地图上所有玩家的 `Player`、`G::MapState`、NPC 与地图计时器 | 每张地图一个串行任务（第 3b 阶段；之前是唯一的世界所有者任务） |
| `G::RealmState` | 帮派、队伍、好友、名字表、世界聊天等跨地图状态 | 一个 realm 任务 |
| `G::Data` | 物品、技能、商店、任务 IR……全部只读目录 | 不加锁：`Arc<G::Data>` |

所有者之间只发消息：有界队列，满了就拒绝并告诉发起方（Nakama `MatchSignal`）；没有跨所有者的锁，也没有跨所有者的事务。

仙侣奇缘里玩家之间转移物品都发生在一张地图内：面对面交易要求双方同图且在一屏之内（`direct_trade::players_are_near`），摆摊购买同样（`vending.rs`），邮箱只承载系统奖励。所以交易和摆摊在一个地图所有者里原子完成，不需要跨地图事务。以后如果加玩家之间的跨图邮寄，用"先写库、再通知在线收件人"（TrinityCore 邮件）或带去重的 outbox（BitCraft）。

地图切换是一次交接：源地图把 `Player` 按值移交（`Box<Player>`，Rust 的所有权保证玩家只在一处），目标地图可以拒绝（满员、未就绪），拒绝时玩家留在原地并收到 `on_transfer_failed`（BitCraft `transfer_player`）。

进程级 `OnceLock` 全部并入 `G::Data`，测试可以各自构造。

### 4.5 实体

引擎拥有 `EntityId`、所在地图、坐标、朝向、移动状态、可见性；玩家、NPC、地面物品、宠物都是实体。游戏的其余数据挂在自己的结构里，用 `EntityId` 关联。移动校验和通行检查只看实体和地图，不再接收 `PlayerState`。

别人看到的玩家信息不是第二个结构，而是同一份 `Player` 上的字段级复制标记：只给自己、给别人、给所有人、不下发（BigWorld / KBEngine 的 `OWN_CLIENT`、`OTHER_CLIENTS`、`ALL_CLIENTS`）。`engine-sync` 按标记编码。

### 4.6 协议

第 4 阶段把协议分两层：

- 引擎消息（`engine.fbs`）：握手与登录、resume、心跳、延迟探测、移动、快照与增量、时间、断线原因，以及一个游戏载荷 `GameMessage { kind: u16, payload: [ubyte] }`。
- 游戏消息：仙侣奇缘现有的 25 个 schema，装在 `GameMessage` 里。

网络上依旧只有 FlatBuffers 二进制帧，no-JSON 规则不变。协议分层需要客户端同版更新：网页版和桌面版的客户端本来就随服务端一起发版，旧客户端由现有的 `LOGIN_VERSION` 检查拒绝并提示更新。

### 4.7 存储

`engine-persist` 提供：

- SQLite 连接：WAL、busy timeout、新文件 0600、`user_version` 迁移。迁移分两组：引擎表（`accounts`、`characters`、`active_names`、`resume_tokens`）和游戏表（由游戏注册，比如仙侣奇缘的 `guild_registry`、`reward_ledger`、`restore_commands`），各自记版本。
- 版本化存档信封：`{format, version, saved_at_unix_ms, payload}`，payload 是 `G::Player`，升级走 `G::migrate_save`。现有存档格式（`xlqy3-player` v12）原样兼容，线上存档不迁移。
- 后台快照写盘：按键"最新值覆盖"，外加追加型日志；不认识具体类型。

### 4.8 为什么不用 ECS

客户端是 Bevy，服务端改 `bevy_ecs` 会更像框架。但这需要重写 24 万行里的大部分世界逻辑，而且解决不了眼前的问题（依赖方向、锁内 IO、两份玩家状态）。本轮用 trait + 串行所有者 + 类型化效果；第 3 阶段之后地图内部已经和游戏分开，再评估地图所有者内部要不要换成 ECS，届时不影响游戏层接口。调研里的 Rust 服务端（Veloren、Valence）都是一个 ECS tick 跑整个世界，不按地图分片。

### 4.9 AOI 与同步

- 网格格子约一屏大小（原版视野 1024×768 像素，见 `vending::SOURCE_VIEW_WIDTH` / `SOURCE_VIEW_HEIGHT`），广播范围是 3×3 邻格，再加上传送点连通的格子（BrowserQuest）。进出格子和订阅变化各有一段滞回，避免在格子边界来回抖动（Veloren）。
- 两个节奏：每个玩家"客户端已知的实体集合"慢节奏比对，约每秒一次，产生出生 / 消失帧（TrinityCore）；变化的字段每 tick 从脏集合里刷出增量。
- 每个格子的增量编码一次，同样的字节发给格子里的所有观察者（Veloren、Colyseus）。出生帧总在引用它的事件之前；进入地图和 resume 时发完整快照。位置只在移动期间发送。
- 去掉每张地图一个 tokio broadcast 通道：通道满了会覆盖最旧的消息，慢的接收方只收到 `Lagged`，事件就丢了。改为所有者按格子扇出到每个会话的有界出站队列；出站队列满了就带原因断开这个客户端（Nakama、Valence），慢连接不拖住地图。

### 4.10 节拍与背压

- 所有者的 tick 周期固定（40 ms）。现在的 `engine-clock` 落后 1 秒以内会连续补帧（最多 25 帧背靠背），Veloren 正是因为这种补帧造成约 2 秒的忽快忽慢才把它去掉。第 3a 阶段改为最多补一两帧、其余丢弃，并把真实经过的时间传给 tick。这是行为变化，单独一个 PR，跑全部 E2E。
- 每个所有者有卡死看门狗（TrinityCore 的 `FreezeDetector`）、按阶段的 tick 耗时统计和超时日志。
- 每个会话每轮处理的命令有上限，剩下的留到下一轮（TrinityCore 每会话每轮最多 100 个包）；入站和出站队列按字节设上限（Valence）。
- 所有者里不做数据库调用：存档走单写线程批量提交，加载走只读连接，写失败 fail closed（Veloren）；自动存档每 tick 存一小片，不在同一时刻全写（KBEngine）。

## 5. 工作规则

1. 每个阶段拆成多个 PR，每个 PR：服务端全量测试（`cargo test --release --workspace --features xlqy3-server/test-world-harness`）全绿；动到会话、世界、存储或协议的 PR 额外跑全部真服务器 E2E（当前 79 个，见 [testing-and-verification](../architecture/testing-and-verification.md)）。
2. 先挪代码再改接口：纯搬迁的 PR 不改行为，改接口的 PR 不顺带搬家，方便审查和回滚。
3. 线上行为、存档格式和协议在第 4 阶段之前保持不变。唯一计划内的例外是 §4.10 的节拍修改（最多补一两帧），单独一个 PR。
4. 新的引擎代码不得出现仙侣奇缘名词；测试数据用 demo 游戏或中性夹具。
5. 合并后照常发版；发版前跑完整 E2E（浏览器、Windows、慢网）。

## 6. 阶段

每个阶段写明完成标准。

### 第 0 阶段：修锁风险

- 断线保存改为锁内准备、锁外写盘。
- 登录、注册、建角、删角路径上的存储和密码哈希放进 `spawn_blocking`。
- 完成标准：单测覆盖"断线保存不在持锁期间调用存储"；全部测试和真服务器 E2E 通过。

### 第 1 阶段：叶子引擎 crate

搬迁已经不依赖游戏类型的代码，建立 workspace 结构和依赖检查：

- `engine-clock`：`simulation_clock.rs`、`world/tick_pacing.rs`。
- `engine-net`：`serving_contract.rs`、`web_origin/`、`ws/link_liveness.rs`、`ws/disconnect.rs`。`ws/latency_probe.rs` 直接解析仙侣奇缘的消息枚举，留到第 4 阶段协议分层；`runtime/panic_log.rs` 和运行时一起进第 2 阶段的 `engine` 门面 crate。
- `engine-persist`：SQLite 连接与有序迁移（`sqlite::{connect, Schema}`）、密码哈希、resume token（接收游戏打开的连接）。仙侣奇缘的表定义、账号表的游戏字段和 `PlayerState` 编解码留在游戏层。版本化信封里的迁移和仙侣奇缘的存档历史绑在一起（版本 0 的旧档、必有字段的检查），要等第 2 阶段引入泛型 `G::Player` 后再抽。
- 加 `tools/check_engine_boundary.py`（或等价的 Rust 测试）并接入 CI。
- 完成标准：游戏层只通过 `engine_*` 路径使用这些功能，旧路径删除；边界检查在 CI 里运行。

### 第 1b 阶段：清掉引擎里的仙侣奇缘假设

§2.1 列出的三处，各一个小 PR，行为不变：

- `engine-clock`：帧长和最大落后量由游戏传入（仙侣奇缘传 40 ms 和 1 秒），受控时钟按游戏的帧长推进。
- `engine-persist`：`password::check` 只认 Argon2；"加哈希之前的明文行"的兼容和升级在仙侣奇缘的登录路径里做。
- `engine-net`：消息大小上限、写超时、心跳和静默上限放进一个带默认值的配置结构，由游戏传入。
- 完成标准：引擎里不再有只对仙侣奇缘成立的常数和分支；引擎自己的节拍测试用不同于 40 ms 的帧长。

### 第 2 阶段：会话 actor 与类型化命令

现状（读 `ws.rs::game_loop` 得出）：一个约 700 行的 `tokio::select!`，事件源固定为：被顶号信号、客户端帧（带空闲超时）、会话通道、地图广播、6 个游戏计时器（普攻、技能、原版睡眠、屏幕淡入淡出、助手 tick、效果 tick，其中两个按墙钟、四个按模拟时钟）、心跳。每个分支直接调用 `crate::session::*`，处理函数拿 `(account, revision, player, world, storage, writer, …)`，自己写帧。

拆成五步，每步一个或几个 PR：

- **2a 会话驱动器**：新建 `engine-session`，提供通用的 `drive(link, handler)` 循环和 `SessionHandler` trait（`on_inbound`、`on_event`、`on_map_event`、`deadlines()` / `on_deadline(kind)`、`before_event`、`on_heartbeat`）。计时器统一成"各自声明时钟域（模拟 / 墙钟）和截止时间"，由驱动器按原来的优先顺序等待。仙侣奇缘的循环改写成 `XlqySession: SessionHandler`，行为不变。完成后 `ws.rs` 只剩握手、登录阶段和把连接交给驱动器。
- **2b 输出队列**：处理函数改为写进引擎的 `Outbox`（保序），由驱动器在处理结束后统一发送。先保持字节帧，再把 `Outbox` 的元素换成 `G::OutMessage`（类型化），最后加 `Send` / `Broadcast` / `Persist` 效果。注意：传输层（`ws::ChannelWriter`）把每次 `write` 当成一整帧（逐帧做多语言并作为一条 WebSocket 消息发出），所以 `Outbox` 必须逐帧保存、逐帧投递，不能拼成字节流。类型化之后，一条 `Outbox` 元素就是一次写入；命令的事务性回复以前先写进字节缓冲、再一次写出（一条 WebSocket 消息里有多帧），现在用仙侣奇缘的 `Outgoing::Batch` 保留这一点，线上字节不变。跨玩家提交（交易、摆摊、改名等）在处理函数里最多等对方会话 5 秒；这期间写出的帧会等处理结束才发出，顺序不变。效果的规则见 §4.2：目标写 id、执行效果时产生的效果排到下一轮、投递时机显式、处理函数同步。

  `Send` / `Broadcast` / `Persist` 分三步做（2026-12-04 定）。第 3a 阶段之前，所有游戏逻辑还在世界锁上串行执行；这时把效果攒到处理结束再执行，只会改变消息顺序，没有好处。所以这三步只做到"统一入口"：调用方按 id 指名目标，入口当场执行，行为和顺序都不变。第 3a 阶段只改入口的实现（改成所有者的效果队列），不再动调用方。
  - **2b-3 玩家邮箱（`Send` / `Event`）**：每个在线角色 7 条按业务分的通道（NPC 命中、战斗奖励、摆摊、金币更新、远程召回、好友列表、私有消息），收发两侧原来是 `World` 上的 14 个表、约 260 处直接使用。现在集中到 `world::mailboxes`：每种投递一条带类型的 `Lane<T>`（`open` / `take_receiver` / `close` / `post` / `address`），`Mailboxes` 负责整组的开、关和改名。按名字投递用 `post`；要在释放世界锁之后再投递的，取一个 `Address<T>`。通道、优先级和顺序不变。
  - **2b-4 广播范围（`Broadcast`）**：盘点后不单独做（2026-12-04）。地图范围已经只有一个入口 `MapInstance::broadcast`（160 处调用）；视野、队伍、帮派、世界聊天只是游戏按成员名单在玩家邮箱上逐个 `post`（3 个循环）。这两样在第 3c 阶段一起换成 `engine-sync` 的范围投递，现在单独收口没有收益。
  - **2b-5 存盘请求（`Persist`）**：后写缓冲进引擎，`engine_persist::write_behind`：游戏定义待写批次（`Batch`：吸收一条变更、是否为空、失败的行放回最前），引擎负责唯一的后台写任务、合并唤醒、在阻塞线程上写、失败重试和 `flush` 屏障。仙侣奇缘的 `storage_snapshot::SnapshotSink` 只剩记录类型（角色快照、帮派表、奖励流水）和写法；demo-grid 的自动存档也改用它，引擎接口有了第二个使用者。需要"写成功才回复"的交易类存盘（`save_two_players_if_revisions` 等）留到第 3a 阶段，随所有者一起改成存盘结果事件。
- **2c 命令注册表**：`handle_authenticated_input` 按命令族拆成处理模块，注册到表里。每条登记命令种类、需要的会话阶段（登录中 / 选角 / 在线 / 切图中）、执行域（连接 / 地图 / realm）、解码和处理函数（TrinityCore 的 opcode 表）。阶段不对的命令直接断开连接（Veloren）。每个处理函数有进程内单测。
  2026-12-04 定：2c 先做"命令表 + 阶段闸门"，不搬处理函数。盘点后在线分派比原计划大得多：`handle_authenticated_input`（1,111 行）之后还有 `handle_msg_inner`（6,819 行，45 个顶层分支），两者之间是任务 VM 准备、发布顺序和事务提交。把这 8,000 行分支拆进模块只是游戏内部的代码组织，不是引擎和游戏的边界，风险却很大。引擎边界需要的是：引擎知道有哪些命令、各自允许在哪些会话阶段、将来在哪个执行域运行，并由引擎的闸门挡住阶段不对的命令。
  - **2c-1 命令表（`engine_session::commands`）**：`Registry<H>` 登记命令名、`Phases`（登录 / 选角 / 在线）、`Domain`（连接 / 地图 / realm）和游戏自己的处理标记 `H`；`route(name, phase)` 给出 `Run` / `WrongPhase` / `Unregistered`。仙侣奇缘的 `commands::COMMANDS` 登记全部 108 个 `C2sMsg`（`C2sMsg::name()` / `C2sMsg::NAMES`，测试保证一个不漏），三个入口（登录循环、选角循环、在线 `on_frame`）先查表再分派，取代原来"逐个探测"的写法。阶段不对或未登记的命令照旧忽略（原来的各阶段代码就是忽略）；改成断开连接是单独的一步。demo-grid 也用命令表。
  - **2c-2 阶段不对的命令（2026-12-05）**：引擎的命令表可以选 `OutOfPhase::Ignore`（丢掉，保留连接）或 `OutOfPhase::Disconnect`（断开，Veloren 的做法），`lobby::gate` 是唯一的闸门，返回 `Gate::{Run, Ignore, Disconnect}`；登录、选角循环和在线的 `on_frame` 都用它。demo-grid 选断开，有两个真服务器测试（登录前发聊天、在线时再登录都被断开）。仙侣奇缘先保持忽略：审计三个客户端发现手机和网页伴侣客户端只在当前连接进入世界之后才发在线命令，但 Bevy 客户端（网页和原生）会在角色列表、创建角色和登录界面发在线命令（快捷键 Z 坐下、Q 上下坐骑、G 商城、J 日志、两次 R 取消交易都不看当前界面；J 还会让日志请求一直挂着，进游戏后日志窗口不再加载），自动重连时新连接还没进入世界，界面和快捷键却仍然可用，走路、技能、聊天、语言切换都可能在登录或选角阶段到达。现在就断开会把这些玩家踢下线。先在 Bevy 客户端加发送闸门（当前连接进入世界之前不发在线命令），等旧客户端都更新后再把仙侣奇缘的命令表改成断开。第 3b 阶段（如果做）按 `Domain` 把命令送到地图或 realm 所有者。
- **2d 生命周期进引擎**：登录、resume、顶号、托管、断线保存的流程搬进 `engine-session`，游戏只提供钩子（校验账号、加载/保存角色、`admit`、上线/下线处理）。账号级在线表是唯一依据，同一账号的登录串行处理；旧连接还没断时又来新连接要去重（Colyseus）；停机分阶段：停止准入 → 分离客户端 → 存档 → 退出。"顶号 = 重新绑定常驻玩家"要等玩家归所有者，在 3a 完成。
  - **2d-2 顶号与停机（`engine_session::takeover`、`engine_session::shutdown`）**：`Takeover` 信号（请求、重启标记、强制、中止任务，实现驱动器的 `Signal`）；`escalate(sessions, reason, grace, force_grace, still_held)` 统一了顶号和平滑重启的"请求 → 等待 → 强制 → 等待"，报告 `Released` / `ReleasedAfterForce` / `Stuck`；`stop_requested()` 等 SIGTERM 或 Ctrl-C。游戏保留策略：哪些会话属于一个账号、旧客户端重连保护、踢下线文字，以及 `Stuck` 时怎么办（仙侣奇缘：中止任务，在没有断线存档正在写入时不存档释放角色）。
  - **2d-3 登录与选角循环（`engine_session::lobby`）**：引擎跑登录阶段和选角阶段：取帧、用游戏的解码器解码、查命令表，只把本阶段允许的命令交给游戏的 `login` / `select` 钩子；钩子自己回复并说明下一步（`LoginStep::{Continue, Authenticated, Entered, Leave}`、`SelectStep::{Continue, Selected, Leave}`）。`lobby::allowed` 是唯一的阶段闸门，在线阶段的 `on_frame` 也用它。仙侣奇缘的 `ws::login_phase` 改为 `XlqyLobby`；demo-grid 登录后直接 `Entered`（没有选角）。
  - **2d-4 账号级在线表（`engine_session::online`）**：`Online<L, P>` 记每个在线角色的所有者：连着客户端的会话（`Linked`：账号、令牌、游戏的连接状态 `L`）或没有客户端的所有者（`Parked`：账号、游戏状态 `P`，离线托管或顶号后留给新登录的角色）。规则只在这里：一个角色一个所有者、一个账号同时只有一个角色（`claim` 返回 `Busy::Character` / `Busy::Account`），只有持有令牌的会话能放开或交出角色（`owns` / `release` / `park`），停着的角色只能回到同一个账号（`unpark`），改名整体搬走（`rekey`）。仙侣奇缘的 `character_sessions` 和 `managed_characters` 合成 `World::owners`；demo-grid 的房间也用它（账号就是名字，连接状态是邮箱）。"顶号 = 重新绑定常驻玩家"在 3a 完成（#77）。
- **2e 单份玩家状态**：并入 3a（§4.3）。原方案"会话 actor 是 `Player` 的唯一写者，`World.online` 改为公开投影"作废。

原有的第 2 阶段要点：
- 把 `handle_authenticated_input`（约 1100 行的分派）改成注册表：每个命令族一个处理模块，返回效果，不再直接写帧。
- 引擎接管登录、重连、顶号、托管的生命周期；`ws.rs` 不再调用 `crate::session::`。
- 玩家状态只有一份，归所有者（§4.3），在 3a 完成。
- 完成标准：`ws.rs` 对 `crate::session` 零引用；命令处理有进程内单测（不起网络）；第一批时间线测试并行运行。

### 第 3 阶段：状态归所有者，拆 World

- **3-0 只读数据出锁（`G::Data`）**（2026-12-04 加，第 3a 阶段的前置）：`World` 现在约 100 个字段，其中物品、技能、NPC 模板、通行、传送点、坐骑、商店、合成、任务 IR、任务目标、掉落、死亡脚本、PK 规则等只读目录约 650 处直接访问，都在世界锁里；另有十来个进程级 `OnceLock` 目录（坐骑渲染、宠物坐骑规则、目标、任务标记、精灵、AFK 显示、地图目录……）。先把它们收进一个 `GameData`（运行时会变的掉落、死亡脚本和采集状态不算，留在 `World`），`World` 持有 `Arc<GameData>`，调用改为 `world.data.items` 这类写法；需要时可以把 `Arc` 克隆出去在锁外用。测试要改目录时用 `Arc::make_mut`。进程级 `OnceLock` 随后逐个并入。这样每个地图所有者和 realm 所有者以后共享同一份数据，`Game::Data` 也有了现成的类型。
- **3a 唯一的世界所有者**：现在跑 NPC 的世界任务（`world::tick_loop`）升级为 `World` 的唯一所有者，会话通过有界通道把命令发给它，世界锁取消。`World.online` 成为唯一的 `Player`（2e 并入这里），会话本地那份删除；8 对会话通道改为所有者经会话路由的事件；模拟时钟计时器跟玩家进所有者；顶号变成重新绑定，断线托管变成没有连接的常驻玩家；节拍改为最多补一两帧（§4.10）。今天的游戏逻辑本来就在世界锁上串行，这一步基本不减少并行度；会话里锁外的那部分（编码、多语言）仍在各会话任务里并行。
- **3a 的拆分（2026-12-04 盘点）**：在线处理函数今天除了等世界锁，还在等三类东西，单一所有者里都不能等，必须先改：
  1. **同步存盘**：会话代码里的直接 `db::` 调用。在线阶段的是事务提交：`save_player_if_revision`（6）、`save_players_if_revisions`（4）、`save_player`（4）、`save_two_players_if_revisions`（3）、`save_player_and_enqueue_restores_if_revision`（2）、`rename_player_and_partner_if_revisions`（1），以及排行榜的 `active_players`、角色命令队列。登录和选角阶段的（校验账号、注册、角色列表、读档）留在连接任务里，不受影响。做法：引擎提供"写成功才回复"的存盘请求（写盘线程执行，完成事件回到所有者），游戏把这些提交改成请求加完成事件。
  2. **等别的玩家**：9 处带超时的等待、20 个 oneshot 回复（面对面交易、摆摊购买、远程召回、改名、共享任务操作等）。两个玩家都在同一个所有者里之后，这些变成所有者内部的一次同步修改，不再跨会话等待。
  3. **玩家的两份状态**：会话本地的 `PlayerState` 和 `World.online` 之间约 127 处手动同步（`online.insert`）。所有者持有唯一一份之后删除。
  另外：会话里按模拟时钟走的 4 个计时器（普攻、技能、效果 tick、助手 tick）跟玩家进所有者。顺序：先 1（每个提交单独一个 PR），再 2（每种跨玩家流程一个 PR），最后 3 和计时器，同时把世界任务变成唯一所有者。
- **3a 的迁移方式（2026-12-04 起）**：上面三类等待互相卡住（会话保留自己那份玩家时，跨玩家等待和提交等待去不掉；它们不去，世界又不能只有一份玩家），所以不一次性重写，而是把命令逐个族改成"世界任务"：
  - `session::world_job::run(world, player, job)`：在一次世界锁里，先把会话里的那份玩家写进 `World.online`，在世界的那份上执行同步的 `job(&mut World, name)`，再把结果取回会话。任务里没有 await，以后原样搬进世界所有者（`engine_host::Owner`）。
  - `world_job::with_player(world, name, body)`：给任务体世界和一份玩家副本，结束时写回 `World.online`；处理函数原来"锁着世界、手里有会话那份玩家"的写法原样搬进去。
  - 转换由脚本做：一个命令分支第一句就是加锁、之后再没有 await、不碰共享的 `world` 和 `writer` 的，整段变成任务（回复先收集，在传出错误之前按原顺序发出）；分支里"先加锁算出结果、再在会话里发回复"的锁块，单独变成任务，块里不能有 await、`writer`、提前返回或 `?`。
  - 进度：`SetPkMode`（#45）；15 个帮派命令（#47）；10 个物品命令的锁块（#48）；组队、摆摊、对话、移动的锁块（#50）；会话事件和计时器里的 52 个锁块（#51）；带提前返回（`ControlFlow`）或 `?` 的锁块（#52）。
  - 整条命令变成一个任务（#53 起）：命令里唯一的 await 是世界锁的，整条命令包进一个任务，里面的多次加锁合成一次。回复写进任务自己的发件箱（任务里叫 `writer`），会话在任务结束后、传出错误之前把它接到自己的发件箱后面，顺序不变。命令里已有的任务改用 `world_job::run_in`（已经拿着世界时用）。
  - 只为加锁而 async 的辅助函数配一个同步孪生 `*_in(…, world: &mut World, …)`，异步版本加一次锁后调用它；只读数据的（`state_update`、`attr_update`）孪生接 `&GameData`。转换由脚本做，脚本拒绝在锁里碰存储：在两次加锁之间读存档的函数（爬塔进度、爬塔排行）保持异步，等 3a-1 的存盘请求。
  - 剩下的命令卡在：等别的会话（交易、摆摊购买、远程召回、改名）、存盘提交、技能释放和攻击结算里的脚本闸门、移动命令递归调用命令分发，以及事件处理函数和计时器。
  - **脚本闸门**（`script_gate`，进程级）：死亡脚本、奖励流水里的任务脚本和延迟的物品脚本共用进程级的脚本变量，所以从脚本执行一直持有到这个角色的存盘提交成功，失败时回滚脚本状态。击杀带死亡脚本的 NPC 时才取（命中先把 NPC 标成"结算中"，取到闸门后再结算）。闸门被别的角色占着时只能等，任务里不能等，所以攻击结算和技能释放还不能整个变成任务。所有者模型里它是所有者的一个资源闸门：要它的任务在闸门被占时挂起，放开后按到达顺序补跑（`engine_host::Owner` 现在只有按键的闸门，要加按资源的）；击杀结算拆成"命中"（任务）→"结算"（要闸门的任务）→"提交"（存盘请求）→放开闸门。这一步和 3a-1 的事务提交一起做。
  - 全部写会话那份玩家的地方都变成任务以后，会话那份连同前后的复制一起删除（3a-3），世界锁再换成所有者（3a-5）。
  - 3a-3 分三步：① 剩下在任务外写会话那份玩家的地方搬进任务；② 会话里的玩家换成只读的 `SessionPlayer`，任务外再写就编译不过；③ `run` 不再把会话那份写进世界，`World.online` 是唯一的写入目标，会话那份只是缓存，最后把读也改成任务里读或者读快照，缓存删除。
  - 3a-3 的进度（2026-12-05）：② 没有提交，而是当作普查用：把会话的玩家临时改成只读再编译一次，编译器列出任务外的每一处写（最初 212 处）。① 按普查分三批完成（#61、#62）：118 个单句和 17 段加锁区域包成任务，30 个异步包装改成跑同步孪生的任务，14 个藏在条件和 `match` 里的调用就地换成等待的任务，最后手改技能释放、效果 tick、物品使用、通天塔结算、GM 运营事件和战斗击杀。普查只剩会话那份玩家创建的地方和助手的端口。③ 在 #63：玩家在线时任务直接改世界那份，会话那份只在任务后刷新；嵌套在任务里的 `run_in` 仍先写入（那里的玩家是外层任务正在改的副本）。别的玩家的任务对这名玩家世界那份的改动（队长、帮派称号、互加好友、地图重置清掉的目标）不再被这名玩家的下一个任务覆盖，都是赋值，和通知它们的私信重复执行也无害。测试里直接改在线玩家来布置场景的，改用测试用的 `world_job::publish` 写进世界。
  - 3a-5（世界锁换成所有者）：① 直接加锁的地方改成任务（#65，`world_job::on_world`，约 190 处；剩下带提前返回、以 `drop` 结束的区域和世界 tick）。② 原计划让所有任务成为 `'static + Send`（把输入移进任务、输出带回）；2026-12-05 量过：给任务加这个约束编译出约 1,200 个借用错误（任务借用会话的发件箱、视野、版本号、发布列表）。借调用方栈的"作用域任务"在调用方的 future 被遗忘时不安全，所以改为：`engine_host::Owner` 增加租约（#66：`lease` / `lease_for(key)` / `try_lease` / `blocking_lease`，和投递的任务、tick 公平排队；被闸住的键 `lease_for` 会等），以及没有任务、只发租约的被动所有者。`SharedWorld` 换成 `engine_host::Owner<World, String>`（#67，被动），所有 `.lock()` 换成 `.lease()`。任务改成 `'static` 留到真正需要它的地方（3b 跨地图交接）逐步做。③ 接下来按顺序打开所有者的功能：世界 tick 交给所有者的 tick（#73：被动所有者用 `Owner::start` 启动任务；每帧是同步的 `world_frame`，等脚本闸门的每日清理交给 `Ctx::after`，排名刷新和全服经验提交交给一个存盘助手任务，调试时钟的帧确认等这些工作做完）；事务提交改成存盘请求 + 完成事件，提交中用 `lease_for` / `run_for` 的按键闸门挡住别的玩家对这名玩家的任务（3a-1b，#74：`world_job::storage::request` 一次闸住提交涉及的所有角色，写在存盘线程上跑、不占着世界，结果和 `KeyHold` 一起交回，调用方保留或回滚改动后丢掉 `KeyHold` 放开；持有者自己的任务不受影响；别人对这些角色的按键访问要等。下一步：跨玩家的访问改成按键的，跨会话的提议往返改成所有者里的一次修改）。④ 跨会话的提议往返（交易、摆摊、远程召回、改名、远程队友修改、客户端队伍变量、全服物品和经验、好友）改成在世界里一次改两边：发起方闸住双方的键，一个任务里计划两边的改动，存盘线程写两行，再把同样的改动落到两份世界副本，对方的客户端消息走它的邮箱。前提（#75）：世界记着每个在线角色的存盘版本号（`World::storage_revisions`，会话和离线托管在每个处理函数前后同步，取较新的）；会话处理客户端帧和计时器时闸住自己角色的键（`hold_character`，按持有者可重入：`acting_for` 把任务标成某个持有者，`World::key_holders` 记谁闸的），所以别人对它的改动不会落在处理函数的快照和提交之间（否则失败回滚会用旧快照覆盖别人的改动，物品会多出或丢失）；处理函数开始和每次等待前取世界的那份玩家和版本号（同一次租约里一起取）。会话事件原来不闸键（还走提议的事件要等发起方提交，闸了会互相等）；提议全部去掉以后，除地图事件以外的会话事件也闸自己的键（地图事件只在世界任务里改角色）。好友在 #75 改完，客户端队伍变量和改名在 #76，全服经验、全服物品、远程队友修改、摆摊和交易随后；远程召回最后改：它要换对方的地图订阅和视野，等第 3c 阶段视野放进世界以后，在世界里一次改完。
- **3b 每张地图一个所有者 + realm 任务**：处理函数已经拿地图域的上下文（2c、3a），按地图拆开主要是机械工作。地图切换按值交接；帮派、队伍、好友、名字表、世界聊天进 realm 任务。先用现有 soak 测试量出 3a 的 tick 耗时和队列深度再定时机。2026-12-05 量过（#78：世界所有者每分钟记一次 tick 数、任务数、租约数、最长占用和最长等待）：soak 16 个机器人连续登录、跑动、聊天、攻击、下线 6 分钟，每分钟 1500 帧（25 Hz，一帧没丢）、约 66.5 万次租约（每秒约 1.1 万），最长占用 11–26 ms、最长等待 11–26 ms，都在 40 ms 一帧和 50 ms 慢任务阈值之内。结论：现在的规模一个世界所有者够用，按地图拆所有者暂不做；触发条件是线上日志里的最长占用持续接近一帧（30 ms 以上）或出现丢帧，届时按这里的计划做。租约次数偏多（每条命令拆成很多小租约），合并成整条命令一个任务能降下来，和拆地图无关。热点地图的应对：分线或副本实例，寻路和重 AI 移出所有者，空地图休眠、有人看到时 NPC 才醒。
- **3c `engine-space`、`engine-sync`**：网格 AOI、已知集合比对、按格编码、复制标记（§4.9），去掉每地图 broadcast 通道。`passability` / `movement` / `snapshot` 只依赖实体和地图。
  - 2026-12-05 定（3c 收尾）：
    - `engine-sync` 只放已知集合 `Known<K>`：客户端被介绍过、还没被要求忘掉的实体；`introduce` / `forget` 只在真的变了时返回 `true`，`refresh` 整体替换并按键给出出现 / 消失。`engine_space::Interest` 每个观察者的集合、仙侣奇缘 `SessionVisibility` 的 `visible_ids` / `source_ids` 都换成它。
    - 按格缩小投递候选人（用 `Interest` 只把事件投给附近的玩家）暂缓：现在世界把地图事件投给这张图上每个在线玩家，由各自的视野过滤，16 个机器人下世界最长占用 11–26 ms。和 3b 用同一个触发条件（持续 ≥ 30 ms 或丢帧）。要做时在 `World::deliver_map_events` 里按位置选人，会话的过滤不变。
    - 每格只编码一次暂缓：编码和会话无关（本地化在传输层），所以以后可以在投递时编一次、让原样转发的会话直接发同一份字节，不改协议；要等性能数据说明编码是瓶颈。
    - 字段级复制标记（只给自己 / 给别人 / 给所有人）不做：仙侣奇缘已经有分开的类型化投影（给自己的 `StateUpdate` / `AttrUpdate`，给别人的 `player_view`），通用的字段标记只对通用的实体复制协议有用，第 4 阶段的协议分层用不到。
  - 2026-12-04 第一步 `engine-space`：`Interest<K>` 把一张地图的实体放在格子里（格子边长取视野半宽高，查询最多碰 3×3 格），给每个观察者记已知集合，也反向记"谁知道这个实体"。`enter` / `move_to` / `leave` 更新集合并返回 `Changes`：`appeared`（给谁介绍谁）、`vanished`（谁要忘掉谁）、`moved_for`（看着这次移动的观察者）；其他事件发给 `viewers_of`。视野对所有观察者相同，所以看见是对称的；NPC、物品这类实体可以只被看见、不当观察者。结果按键排序，重放时消息顺序一样。随机游走测试每一步都核对已知集合和逐个计算的可见性一致。
  - demo-grid 改用它：房间（`engine_host::Owner` 持有）记每个玩家的邮箱和 `Interest`，移动只发给看得见的玩家，走进视野收到 `Appeared`、走出收到 `Vanished`，聊天仍发给所有在线玩家；不再有所有人订阅的广播通道（`drive` 的地图事件源传 `None`）。
  - 接下来：仙侣奇缘的视野（`SessionVisibility`，带原版的"画面缩放""队伍介绍"等规则）改成在 `Interest` 之上；`engine_session::drive` 的地图事件源从 tokio broadcast 改成通用的 `EventSource`（已完成：`SessionHandler::MapEvents`，引擎给 tokio broadcast 和"从不产生事件"的 `NoEvents` 提供实现）；`engine-sync` 的按格编码和复制标记。
- 进程级 `OnceLock` 并入 `G::Data`。2026-12-04 盘点：启动时从 `data/` 加载、运行时只读的有目标规则（周活跃、赛季、成就）、任务标记表、宠物坐骑规则、坐骑渲染目录、精灵目录、AFK 显示表；另有不算数据目录的：编译进程序的常量表（对话头像路径、内嵌的镶嵌规则）、只在测试里用的缓存、调试路由的串行锁。逐个并入：
  - 已完成：目标规则 `GameData::goals`、任务标记表 `GameData::npc_task_marks`（会话循环钩子在登录时拿到 `Arc<GameData>`，不再读全局）。单元测试的世界从生产数据加载（和原来测试里的懒加载一样），生产的世界在启动时填入。
  - 已完成：精灵目录 `GameData::sprites`、坐骑渲染 `GameData::mount_render`（`MountRenderer`）。`encode_world_snapshot` 改为接收 `&GameData`，登录目录的编码多一个精灵目录参数；`player_view` 接收 `&GameData`，不带渲染器的 `player_view_with` 供任务脚本和测试用，任务脚本发出的视图由世界在广播时用 `GameData::complete_view` 补上坐骑合成图。
  - 宠物坐骑规则（2026-12-04）：规则改变的是宠物和坐骑的派生属性，所以挂在物品目录上（`ItemCatalogue::pet_mount_rules`，启动时在规则对物品目录校验后 `attach_pet_mount_rules`）。`EffectiveItemStats::from_source`、`mount_tier_life`、`source_pet_life_max` 改为接收规则，调用方从物品目录取；单元测试里没挂规则的物品目录回答生产规则（和原来测试里的懒加载一样）。
  - AFK 显示表（2026-12-04）：`GameData::afk_display`。任务快照 `task_state::snapshot` / `snapshot_at` 和 活动任务 的 接取、放弃、记录、刷新改为接收它；会话里的调用用 `task_snapshot(player, world)`：短暂加锁克隆 `Arc<GameData>`，放锁后再生成快照。逐个检查过调用点：没有在持有世界锁（具名守卫、`match` / `if let` / `for` 里的临时守卫）时再加锁。
  - 剩下的不是数据目录：共享 crate 里的两个安装点（物品帧的本地日期、灵泉显示）留着，它们是共享 crate 编码物品帧时用的显示参数，要改得把参数传进 `encode_s2c`；编译进程序的常量表（命令表、对话头像路径、内嵌的镶嵌规则）、调试路由的串行锁，以及只在测试里用的缓存。
- 完成标准：没有 `Mutex<World>`；`world` 对 `session` 零反向引用（2026-12-05 达成，`tools/check_engine_boundary.py` 检查）；`engine-space`、`engine-sync` 不依赖游戏类型；每个所有者有 tick 统计和看门狗。

### 第 4 阶段：协议分层

- 新增 `engine.fbs`，仙侣奇缘消息装进 `GameMessage`；服务端和客户端同版切换，`LOGIN_VERSION` 递增。
- 2026-12-04 改为按连接选择、向后兼容：连接上的第一帧决定协议。带 "ENG1" 标识的引擎帧走信封（游戏帧拆包给游戏、引擎自己回 `Ping`、出站游戏帧装进 `GameMessage`、坏帧断开）；第一帧是普通游戏帧的客户端整条连接保持原协议。这样不需要客户端和服务端同版切换：4-1 先上服务端（`engine_net::envelope`），4-2 各客户端在自己的版本里改用信封，等不再有原协议客户端时再去掉原协议。
- 2026-12-04 4-2 起：信封和协议判断搬进只依赖 `flatbuffers` 的 `engine-wire`，客户端直接依赖它。客户端打开 WebSocket 时提供子协议 `eng1`（`engine_wire::protocol::SUBPROTOCOL`）；新服务端（`engine_net::endpoint` 的路由）同意后这条连接从一开始就走信封，旧服务端忽略这个提供，客户端看到没有子协议就保持原协议。所以客户端可以先于服务端发布。服务端对没有协商、但第一帧是引擎帧的客户端仍按第一帧判断。原生客户端（tungstenite 遇到"提供了子协议但服务端没回"会拒绝握手）不带提供再连一次。一个 `GameMessage` 装的是游戏的一次写出：引擎不看里面，一次写出可以是几帧（必须一起到的批量回复），由游戏客户端按自己的分帧拆开（仙侣奇缘是带长度前缀的 FlatBuffers，`xlqy_wire::split_frames`）。
- 完成标准：引擎只解析引擎消息；客户端和服务端的协议测试通过；浏览器 E2E 通过。

### 第 5 阶段：demo 游戏

- `server/examples/demo-game`：一张小地图、登录、移动、聊天、一种近战攻击、存档。只依赖 `engine*`。随 3a–3c 再加：两张地图之间的切换、一条跨地图消息、顶号和断线重连，用来验证所有者、交接和生命周期的引擎接口。
- 它自己的时间线测试和一个真服务器 E2E 进 CI。
- 完成标准：demo 游戏零仙侣奇缘依赖，CI 通过。

### 第 6 阶段：客户端侧

- `client/crates` 里协议（wire）和核心逻辑（core）按同样的思路分出引擎部分，demo 游戏配一个最小客户端（可以是网页 Canvas）。服务端引擎拆出之后，在引擎仓库里做（§3.2）。
- 2026-12-04 第一步（随 4-2）：客户端链路 `engine_wire::link::ClientLink`。服务端的连接泵会把大帧拆成几条 WebSocket 消息，所以每个客户端都要重组带长度前缀的流；以前 Bevy 网页版、原生版、WASM 门面各写了一份（行为还不一样：网页版遇到坏长度静默清空缓冲，另外两个断开）。现在三个客户端都用 `ClientLink`：重组、按协商的协议拆信封、回 ping，坏流一律断开重连。客户端只看到游戏的一次次写出，再用游戏自己的分帧拆开（`xlqy_wire::split_frames`）。

### 第 7 阶段：独立

- 定名，拆独立仓库，发布 crate；仙侣奇缘作为第一个使用者依赖它。服务端引擎在第 4 阶段完成后就拆，不等第 6 阶段（§3.2）。

## 7. 风险

| 风险 | 应对 |
|---|---|
| 大规模搬迁和日常修 bug 冲突 | PR 小而频繁，合并后立即 rebase 其他分支；搬迁 PR 不改行为 |
| 第 2 阶段改动面最大（`session.rs` 2.5 万行） | 按命令族逐个迁移，旧分派和新注册表并存，直到最后一个命令迁完 |
| 协议分层需要客户端同版 | 放在第 4 阶段，和一次正常发版绑定 |
| 抽象被仙侣奇缘的假设污染 | demo 游戏是硬门槛；引擎边界检查进 CI |
| 性能回退（效果队列、额外的 Arc 克隆） | 第 2、3 阶段前后用现有的 soak 测试对比 tick 耗时、锁持有时间和队列深度 |
| 单张热点地图只能用一个核 | 分线或副本实例；寻路和重 AI 移出所有者；空地图休眠；3b 之前先用 soak 测试量 3a |
| 3a 改动面大（`session.rs` 里的处理函数要换上下文的来源） | 先做完 2b、2c，把处理函数变成"上下文 + 返回效果"；3a 只换上下文由谁提供 |
| 节拍改为最多补一两帧是行为变化 | 单独 PR，跑全部真服务器 E2E 和浏览器 E2E |

## 8. 任务清单

- [x] 设计文档（本文）
- [x] 开源服务端调研与计划修订（[engine-prior-art.md](engine-prior-art.md)）
- [x] 第 0 阶段：断线保存移出世界锁
- [x] 第 0 阶段：登录路径的存储与密码哈希放进 `spawn_blocking`
- [x] 第 1 阶段：workspace 加 `engine/` 成员与边界检查（`tools/check_engine_boundary.py`，CI 的 Python 任务里运行）
- [x] 第 1 阶段：`engine-clock`
- [x] 第 1 阶段：`engine-net`
- [x] 第 1 阶段：`engine-persist`（版本化信封移到第 2 阶段）
- [x] 第 1b 阶段：`engine-clock` 帧长由游戏传入
- [x] 第 1b 阶段：`engine-persist` 只认 Argon2，明文兼容移到游戏层
- [x] 第 1b 阶段：`engine-net` 的上限和超时改为可配置
- [x] 第 2a 阶段：`engine-session` 会话驱动器，仙侣奇缘循环改为 `SessionHandler`（离线托管的循环在 2d 合并）
- [x] 第 2b 阶段：`Outbox` 与类型化效果（`Outbox` 逐帧保序、类型化消息、2b-3 玩家邮箱、2b-5 引擎后写缓冲；2b-4 并入 3c；交易类同步存盘随 3a）
- [x] 第 2c 阶段：命令注册表（2c-1：命令表、会话阶段、执行域和阶段闸门；处理函数不搬，见 2c 说明）
- [x] 第 2c-2 阶段：阶段不对的命令断开连接（引擎：`Registry::out_of_phase`（`OutOfPhase::Ignore` / `Disconnect`）和统一的闸门 `lobby::gate`，登录、选角、在线三处都走它；demo-grid 断开；仙侣奇缘暂时忽略，原因见 2c-2 说明）
- [x] 退役旧客户端（2026-12-05 用户定在下一次发版）：`LOGIN_VERSION` 改成 2，旧客户端登录时收到原版的"客户端版本已经过期，请更新客户端"；第 4-3 步服务端拒绝不说引擎信封的连接（`PlainLinks::Refuse`）；Bevy 客户端加了发送闸门之后，仙侣奇缘的命令表改成 `OutOfPhase::Disconnect`。合并不等于上线，下一次发版时一起生效
- [x] 0.8.26 发版上线之后（2026-12-05）：去掉客户端里对旧服务端的回退：原生版、网页版和 WASM 门面（手机和网页伴侣客户端）都只说引擎信封，服务端不同意 `eng1` 子协议（0.8.25 及更早）就不再退回原协议，而是断开连接、回到登录界面
- [x] 第 2d 阶段：登录 / 重连 / 顶号 / 托管生命周期进引擎（连接管道 `engine_net::connection`、2d-2 顶号与停机、2d-3 登录与选角循环、WebSocket 入口 `engine_net::endpoint`、账号级在线表 `engine_session::online`；顶号改为重新绑定在 3a 完成，#77）
- ~~第 2e 阶段：单份玩家状态~~（并入第 3a 阶段）
- [x] 第 3-0 阶段：只读数据出锁（`GameData`）
- [x] 第 3-0 阶段：进程级 `OnceLock` 目录并入 `GameData`（目标规则、任务标记表、精灵、坐骑渲染、宠物坐骑规则、AFK 显示；剩下的进程级静态量不是数据目录，见第 3 阶段）
- [x] 第 3a-1 阶段：在线存盘不再阻塞异步线程（3a-1a），事务提交改为存盘请求（3a-1b：引擎存盘线程 `engine_persist::writer` 和排行榜试点；#74 起所有在线提交都是 `world_job::storage::request`：按键闸住相关角色，在存盘线程写，调用方应用结果后放开）
- [x] 第 3a 阶段：世界任务成为唯一所有者，取消世界锁，单份玩家状态，顶号改为重新绑定，节拍最多补一两帧（跨会话的提议和请求往返全部改成在世界里一次改完（#75–#83）；命令改成世界任务：锁块（#45–#52）、整条命令（#53 起）；3a-3 单份玩家写入完成（#61–#63）；3a-5 世界放到引擎所有者后面（#65–#67），脚本闸门成为所有者的键（#68）；节拍最多补两帧（#72）；世界 tick 由所有者运行（#73）；提交是存盘请求（#74）；顶号改为重新绑定（#77））
- [x] 第 3c 阶段：`engine-space`（demo-grid 用）、`engine-sync`（`Known<K>`：`engine-space` 和仙侣奇缘的视野都用）、去掉每地图 broadcast 通道（地图事件由世界投递到会话邮箱，#81；视野和订阅放在世界里，#82；远程召回在世界里改，#83）。按格缩小投递候选人和每格只编码一次按测量暂缓，字段级复制标记不做（见第 3 阶段 3c 的决定）
- [x] 第 4 阶段：引擎协议层（4-1 `engine.fbs` 与按连接选择的信封；4-2 客户端改用信封：`engine-wire`、Bevy 网页/原生客户端、WASM 门面（手机和网页伴侣客户端）；4-3 服务端拒绝不说信封的连接（#88）、客户端去掉对旧服务端的回退，0.8.26 起线上只有信封）
- [x] 第 5 阶段：demo 游戏进 CI（现在是 realmkit 的 `examples/demo-game`：登录、聊天、网格移动、近战攻击、存档、心跳、视野；随 3b–3c 再补两张地图之间的切换、跨地图消息、顶号和断线重连）
- [x] 第 6 阶段：客户端侧引擎化：客户端链路 `engine_wire::link::ClientLink`（三个客户端共用）；realmkit 的 `engine-client`（连接阶段闸门 `PhaseGate`、重连退避 `Backoff` / `Reconnect`），仙侣奇缘客户端用它的 `CommandPhase` 和 `Backoff`；demo-grid 有一个只用引擎的无界面客户端（登录、阶段闸门、断线重连，真服务器测试）。后续（连接驱动、网页 demo 页面）记在 realmkit 的 `docs/tasks.md`
- [x] 第 7 阶段：定名与独立：[Shuozeli/realmkit](https://github.com/Shuozeli/realmkit)，仙侣奇缘按 git 提交依赖（§3.2）

### 不属于拆分（按需再做）

拆分本身到上面为止已经做完。下面这一项是扩容，触发条件满足时再做：

- 第 3b 阶段（扩容步骤，不属于拆分，触发了再做）：每张地图一个所有者 + realm 任务，地图切换按值交接。2026-12-05 量过：16 个机器人下最长占用 26 ms、不丢帧，暂不需要；触发条件见第 3 阶段 3b。引擎和游戏的边界不依赖它：`engine_host::Owner` 能承载任意一块状态，拆成每图一个所有者只是游戏多开几个所有者

## 9. 进展记录

- 2026-12-02：本文完成（#11）。从 main `99ac7b3` 开始。
- 2026-12-02：第 0 阶段（#12）：断线保存在锁外写盘，登录路径的存储与密码哈希走 `spawn_blocking`。
- 2026-12-02：第 1 阶段（#13）：`engine-clock`、`engine-net`、`engine-persist` 和引擎边界检查。
- 2026-12-02：第 2a 阶段（#14）：`engine-session::drive` 接管在线玩家的事件循环；仙侣奇缘的各分支原样搬进 `ws/session_handler.rs` 的 `XlqySession`。离线托管（`session::run_managed_character`）还是自己的循环，2d 合并。
- 2026-12-02：第 2b 阶段第一步（#15）：处理函数写进 `engine_session::Outbox`（每次写入一帧），驱动器在每次调用后逐帧投递；处理函数不再接触连接。
- 2026-12-02：第 5 阶段提前（#17）：demo 游戏 demo-grid（`server/examples/demo-game`）只用 `engine-clock`、`engine-net`、`engine-persist`、`engine-session` 跑通登录、聊天、网格移动、SQLite 存档和心跳，4 个真服务器 WebSocket 测试进 CI。它逼出两处引擎接口：`engine_session::FrameSource`（驱动器接受任意帧来源，WebSocket 一条消息一帧）和 `FrameReader::into_messages`。边界检查扩展到 `server/examples/*`。
- 2026-12-02：第 2d 阶段第一步（#16）：连接管道进 `engine_net::connection`（`open` 启动 I/O 泵并给出逐帧写入器（可带逐帧变换，仙侣奇缘用它做多语言）、读取器和 `Link`；`Link::close` 礼貌关闭；`panic_message`）。`ws::handle_ws` 只剩准入检查和会话编排。
- 2026-12-02：调研 11 个开源服务端（Skynet、Pomelo、KBEngine / BigWorld、TrinityCore / AzerothCore、BrowserQuest、Colyseus、Nakama、SpacetimeDB、Veloren、Valence、lightyear / naia / bevy_replicon），摘要见 [engine-prior-art.md](engine-prior-art.md)。据此修订本文：会话任务只管连接，状态归每张地图一个串行所有者加一个 realm 任务；2e 并入 3a；新增 §4.9 AOI 与同步、§4.10 节拍与背压；`Game` trait 补上准入、进出地图、视野、存档前、停机钩子。确认仙侣奇缘玩家之间的物品转移（交易、摆摊）都要求同图同屏，不需要跨地图事务。
- 2026-12-02：第 2b 阶段第二步（#19）：`engine_session::Outbox<M>` 改为类型化：`SessionHandler` 声明 `type Message: Encode`，驱动器在每次调用后逐条编码投递（`Encode for Vec<u8>` 保留原始帧）。仙侣奇缘的处理函数改为推入 `Outgoing`（`Message(S2cMsg)`、其他 FlatBuffers 家族的 `Encoded` 帧、事务性回复的 `Batch`），不再接收 `AsyncWrite`；单测直接读类型化消息（`session::outgoing::game_messages`）。离线托管循环原来写进 `tokio::io::sink()`，现在每轮清空自己的 `Out`。demo-grid 同步改为 `Outbox<S2c>`。线上字节和顺序不变。
- 2026-12-02：梳理各端现状并定下拆仓方案（§3.1、§3.2）：服务端引擎在第 4 阶段完成后拆出，客户端 SDK 拆完后在引擎仓库里做，启动器与分发留在仙侣奇缘仓库。
- 2026-12-04：梳理通用与游戏的划分（§2.1）：引擎 4 个 crate、2,772 行；找出引擎里残留的 3 处仙侣奇缘假设，新增第 1b 阶段；列出还在游戏层、按阶段迁出的通用部分。
- 2026-12-04：第 1b 阶段完成：`engine_clock::pacing::Pacing` 由游戏给出帧长和最大落后量，仙侣奇缘用 `world::SOURCE_WORLD_PACING`（#23）；`engine_persist::password` 只认 Argon2，明文旧账号在 `db::local_sqlite` 里兼容和升级（#24）；`engine_net::liveness::Limits` 收拢链路上限，`connection::open` 接收游戏的配置，仙侣奇缘用 `ws::LINK_LIMITS`（#25）。
- 2026-12-04：第 2b 阶段第三步：玩家邮箱 `world::mailboxes`。14 个收发表合成 7 条带类型的 `Lane`，约 260 处调用改走 `post` / `address` / `open` / `close`；登录、离线托管交接、收回托管、下线各自手写的开关列表改为 `open_all` / `close_link_lanes` / `close_all`。行为不变。
- 2026-12-04：第 2b 阶段第五步：`engine_persist::write_behind`（`Batch`、`WriteBehind`、`Written`）。仙侣奇缘的 `SnapshotSink` 改为它的薄包装；demo-grid 的自动存档改为排队、离开时 `flush`。2b-4 不单独做，并入 3c。
- 2026-12-04：第 2c 阶段第一步：命令表进引擎，`engine_session::commands`（`Registry`、`Phases`、`Domain`、`Route`）。仙侣奇缘 `commands::COMMANDS` 登记全部 108 个 `C2sMsg`（`C2sMsg::name()` / `NAMES`，测试保证不漏），登录、选角、在线三个入口查表分派；demo-grid 也有命令表。
- 2026-12-04：第 2d 阶段第二步：`engine_session::takeover`（`Takeover`、`escalate`、`Reason`、`Escalation`）和 `engine_session::shutdown::stop_requested`；仙侣奇缘的 `take_over_account` 和 `restart::save_everyone` 改用 `escalate`。
- 2026-12-04：第 2d 阶段第三步：`engine_session::lobby`（`Lobby`、`run`、`LoginStep`、`SelectStep`、`Admitted`、`allowed`）。仙侣奇缘登录改为 `XlqyLobby`，demo-grid 登录后直接进入世界。
- 2026-12-04：第 3-0 阶段（#31）：20 个只读目录（物品、技能、NPC 模板、通行、传送点、地图 NPC 名单、坐骑、宠物、商店、合成、装备词条及精炼 / 镶嵌 / 回收规则、花、任务 IR 与目标、PK 规则、活动日历、登录目录）收进 `world::GameData`，`World.data: Arc<GameData>`；约 850 处读取改为 `world.data.*`，由编译器逐处指出。启动和测试用 `data_mut()`（`Arc::get_mut`），调试对话别名用 `try_data_mut()`。掉落表、死亡脚本、采集目录在运行中会变，留在 `World`。
- 2026-12-04：盘点第 3a 阶段的阻塞点（见第 3 阶段"3a 的拆分"）。第 3a-1a 步：在线代码里 23 处同步存储调用（事务提交、记录重读、排行榜、角色名表）改走 `runtime::storage_in_place`：多线程运行时上用 `block_in_place` 把这个工作线程上的其他任务交给别的线程，单元测试的单线程运行时上照旧直接执行；参数、顺序、持有的锁都不变。
- 2026-12-04：第 3a-1b 步：引擎存盘线程 `engine_persist::writer::Writer`（一个命名线程按提交顺序执行存盘任务，结果交给任务的 `done` 回调，通常投回所有者成为事件；`run` 供仍在原地等待的代码使用）。仙侣奇缘有 `World::storage_writer`、`StorageResult` 事件和邮箱里的 `storage` 通道；试点是排行榜：0–4 类提交读档任务后返回，结果到达时再发榜单。
- 2026-12-04：第 2d 阶段第四步：WebSocket 入口进引擎，`engine_net::endpoint`（`route`、`Endpoint`、`Refusal`、`LinkSetup`、`Accepted`）：准入（游戏的 `admit`，票据跨过升级一直持有）、入站消息上限、打开链路、在独立任务里跑游戏的连接（panic 被记录，不留半开的 socket）、结束后由游戏的 `finish` 决定是否用重启码礼貌关闭。仙侣奇缘的 `ws_handler` / `handle_ws` 改为 `XlqyEndpoint`；demo-grid 也用它，并新增"浏览器来源被拒"测试。
- 2026-12-04：事务提交改成"存盘请求 + 完成事件"推迟到 3a 一起做。今天处理函数原地等存盘，这段时间整个会话都停着（不读帧、不跑计时器、不处理事件），所以"失败时恢复到提交前"是安全的。如果在会话模型下改成事件，就得给每个提交加"提交进行中"的闸门（暂停这个玩家的命令和计时器），效果和原地等待一样，没有收益。到 3a，所有者在一个玩家提交进行中时只暂停这个玩家，其他玩家照常处理，这才有意义；存盘线程和 `storage` 通道（3a-1b）是它的地基。
- 2026-12-04：第 3a 阶段的引擎部分：新 crate `engine-host`，状态所有者 `Owner<S, K>`。一个任务拥有一块游戏状态，按顺序执行发来的任务（`run` / `post`，有界队列，满了返回 `OwnerError::Full`）；任务可以对某个键（通常是玩家）加闸 `Ctx::gate` / 放开 `Ctx::release`，加闸期间发给这个键的任务（`run_for` / `post_for`）等待，其他任务照常执行，放开后按到达顺序补跑；可选的帧 tick 用引擎时钟的 `Pacing`；统计任务数、tick 数和最长占用时间，超过阈值记日志；最后一个句柄释放时把状态交还。demo-grid 的房间（在线表和事件通道）改由它持有，不再用锁。仙侣奇缘的 3a 改写用它承载世界状态，提交进行中的玩家用闸门暂停。
- 2026-12-04：第 4 阶段第一步：`server/engine/net/schema/engine.fbs`（标识 "ENG1"：`Frame` 装 `GameMessage` / `Ping` / `Pong`）和 `engine_net::envelope`；连接泵按客户端第一帧选择协议（`liveness::Protocol`）。现有客户端都是原协议，不受影响；demo-grid 的测试用引擎协议客户端跑通。
- 2026-12-04：第 3c 阶段第一步：新 crate `engine-space`（`Interest<K>`：网格、视野矩形、已知集合，返回出现 / 消失 / 移动的接收者）。demo-grid 的房间改用它和每个玩家的邮箱，移动只发给看得见的玩家，去掉了广播通道；新增"视野内外"和"离开时消失"两个真服务器测试。
- 2026-12-04：进程级 `OnceLock` 第一批：目标规则（`GameData::goals`，`goals`/`rewards`/`afk::commissions` 的计分函数改为接收规则）和任务标记表（`GameData::npc_task_marks`，`NpcTaskMarkWatch` 持有它）。剩下的目录和原因记在第 3 阶段。
- 2026-12-04：`engine_session` 不再要求地图事件来自 tokio broadcast：`SessionHandler` 新增 `MapEvents: EventSource`，`Io::map_events` 是它的 `Option`。引擎为 `broadcast::Receiver` 实现 `EventSource`（落后的订阅者跳过丢失的事件并记日志，通道关闭即结束），另有不产生事件的 `NoEvents`。仙侣奇缘行为不变，demo-grid 用 `NoEvents`。
- 2026-12-04：进程级 `OnceLock` 第二批：精灵目录（`GameData::sprites`）和坐骑渲染（`GameData::mount_render`）。快照和登录目录的编码、`player_view`、坐骑外观消息都从世界的数据读，测试不再需要先初始化全局。
- 2026-12-04：第 4-2 步和第 6 阶段第一步：新 crate `engine-wire`（`engine.fbs`、`envelope`、`protocol`，只依赖 `flatbuffers`），`engine-net` 重新导出。路由同意子协议 `eng1`，同意了的连接从一开始就走信封。Bevy 客户端的网页版（`WebSocket::new_with_str`）和原生版（TCP 和 Unix socket）提供子协议，服务端同意就收发信封（入站拆包、回 `Ping`、坏帧断开重连），旧服务端照旧走原协议。WASM 门面 `xlqy-web-facade` 同样处理（`engine_subprotocol`、`set_socket_protocol`；`next_outgoing` 装包，`on_message` 拆包），手机客户端和网页伴侣客户端打开 socket 时提供它给的子协议、打开后把服务端同意的子协议告诉门面。入站上限加上信封的最大开销 `MAX_OVERHEAD`。三个客户端的帧重组合并成引擎的 `engine_wire::link::ClientLink`。
- 2026-12-04：进程级 `OnceLock` 第三批：宠物坐骑规则挂在物品目录上（`ItemCatalogue::pet_mount_rules`），派生属性的计算（`EffectiveItemStats::from_source`、坐骑升阶生命、宠物生命上限、升级和锻造的属性预览）从物品目录取规则。
- 2026-12-04：进程级 `OnceLock` 第四批：AFK 显示表（`GameData::afk_display`），任务快照和 活动任务 的处理从世界的数据读。
- 2026-12-04：第 3a 阶段开始按命令族迁移成世界任务（`session::world_job`，迁移方式见第 3 阶段）：`SetPkMode`（#45）、15 个帮派命令（#47）、物品命令的锁块（#48）。
- 2026-12-04：第 3a 阶段的锁块：组队、摆摊、对话和移动（#50），会话事件和计时器（#51），带提前返回或 `?` 的锁块改成返回 `ControlFlow`（#52）。
- 2026-12-04：第 3a 阶段改成整条命令一个任务（#53）：坐下、站立、跑、传送门、好友、组队邀请 / 离队 / 踢人、物品命令、移动物品、装备 / 卸下、拾取、加点、合成提示共 18 条命令。只为加锁而 async 的辅助函数配同步孪生 `*_in`，`write_s2c_messages` 本来就没有 await，改成同步。
- 2026-12-05：第 3a 阶段又有 16 条命令变成一个任务（#54）：装备的镶嵌 / 回收 / 精炼 / 升级窗口、AFK、助手交换、买物品、物品服务、任务动作、合成、开商店、黑屏结束、技能命令、任务命令、邮箱和福利请求。转换脚本按全 crate 的调用图拒绝在锁里碰存储的函数：爬塔进度和爬塔排行在两次加锁之间读存档，保持异步。
- 2026-12-05：`engine_host::Owner` 加 `Ctx::after(key, job)`（#56）：键可以是共享资源，资源被占时任务把剩下的工作交给后续任务，放开后按到达顺序补跑。为脚本闸门准备（见第 3 阶段）。
- 2026-12-05：第 3a 阶段：战斗计时器和事件（#58）、效果 tick 和输入分发（#60）调用的辅助函数都改成任务。
- 2026-12-05：第 3a-3 阶段：会话那份玩家的所有写都搬进任务（#61、#62，按只读普查找出），世界那份成为任务改的唯一一份（#63）。
- 2026-12-05：第 3a-5 阶段：直接加锁的地方改成 `world_job::on_world` 任务（#65）；`engine_host::Owner` 加租约和被动所有者（#66）；世界放到引擎所有者后面（#67，`SharedWorld = engine_host::Owner<World, String>`）。
- 2026-12-05：第 3a 阶段：攻击、强制攻击、用物品、坐骑、资源动作、组队接受、两个调试命令变成一个任务；发布的 `publish` / `rollback` 方法和约六十个只为加锁而 async 的辅助函数（同伴、跳跃、复活、死亡对话、PvP 命中、私信准备、交易暂存）配同步孪生，同伴攻击 / 移动、战斗对象、跳跃、复活变成一个任务（#57）。只是为了 `?` 回滚而写的 `async { .. }.await` 块在孪生里改成立即调用的闭包。127 个孪生按调用图检查过，都碰不到存储。
- 2026-12-05：第 5 阶段完成：demo-grid 加上近战攻击（`C2s::Attack`、`S2c::Hit` / `S2c::Defeated`）：打相邻格子的玩家，三下打倒，回到起点满血；命中和打倒发给双方和看得见目标的玩家（`engine_space::Interest::viewers_of`），由房间所有者的一个任务处理。真服务器测试 12 个。
- 2026-12-05：第 3a 阶段计划中的那一处行为变化（§4.10）：世界 tick 卡顿后最多补两帧（容忍 80 ms，原来 1 s、最多连补 25 帧），其余丢弃并记日志；1 Hz 决策按时钟时间到期（上一次之后一秒），不再数第 25 帧，丢帧不推迟它；受控的调试时钟仍补每一帧。
- 2026-12-05：第 3a-5 阶段：世界 tick 由世界所有者运行（#73）。`engine_host` 加 `Owner::start`（被动所有者之后再启动任务，之前克隆的句柄也能投递任务）、`Tick::replay`（受控时钟跳跃时补每一帧）和 `Frame`（本帧到期时间、下一帧到期时间、丢掉的帧数）。仙侣奇缘的 `tick_loop` 启动所有者的 tick：每帧是同步的 `world_frame`（NPC 移动，到期时 1 Hz 决策）；每日任务奖励清理在脚本闸门被占时交给 `Ctx::after`；每小时的排名刷新和全服经验提交交给存盘助手任务，帧不再等存储；调试模拟的帧确认等这些工作做完再计数。
- 2026-12-05：第 3a-1b 步完成（#74）：所有在线的版本号提交都改成存盘请求 `world_job::storage::request`：按键闸住相关角色（`engine_host::Ctx::gate`），写在世界的存盘线程（`engine_persist::writer`）上跑、不占着世界，结果和 `KeyHold` 一起交回；调用方保留或回滚改动后丢掉 `KeyHold` 放开。一次请求只在所有键都空闲时一起闸住，所以两个请求不会互相等。改了断线存档、离线托管的进入和到期、进入世界时的迁移存档、恢复角色、面对面交易、摆摊购买、好友、改名、远程召回、远程队友修改、远程客户端队伍变量、全服物品和全服经验。离线托管到期不再在写盘期间占着世界，改为闸住这个角色，重新连上的认领等这个键。脚本闸门的放开和这里共用一段代码。
- 2026-12-05：第 3a 阶段（#75）：世界记着每个在线角色的存盘版本号（`World::storage_revisions`，副本和版本号总是一起变）；会话处理客户端帧和计时器、离线托管处理每秒计时器时闸住自己角色的键（`world_job::storage::hold_character`，按持有者可重入）；好友的增删不再向对方会话要提议，发起方闸住双方、在世界里改两边、写两行，对方的好友列表走它的 `friend_list` 邮箱。`PrepareFriendMutation` 和它的提议类型删除。
- 2026-12-05：第 3a 阶段（#77）：顶号改为重新绑定。被顶掉的会话不再存档、新登录也不再读档：它把角色留在世界里、没有连接（由离线托管的 actor 照看），等新登录 60 秒（`TAKEOVER_DETACH_GRACE`）。新登录再选这个角色时把活着的角色重新绑定到新连接；选了别的角色就先存档放开它（`release_detached_characters`、`ManagedCharacterCommand::Release`）；没人回来就到时存档放开（不进离线挂机）。被强制释放的会话仍然存档。交给 actor（和离线托管）时取世界里那份角色。真服 E2E 加了顶号后同一角色在原地继续的用例。
- 2026-12-05：第 3a 阶段（#76）：客户端队伍变量不再向队友会话要提议：发起方在世界里检查队友（在线、同图、两人同队），自己的提交成功后把变量设到队友当前的状态上（以前用准备时的整份快照覆盖，中途的改动会丢）。改名：发起方从计划到提交一直闸住伴侣的键，伴侣的行和发起方的一起写，之后只改伴侣世界副本里的 `partner` 字段并记下它的版本号，`PlayerRenamed` 走伴侣的 `messages` 邮箱。删除 `PrepareClientTeamVariable`、`PrepareIdentityRename` 和它们的请求、提议类型。
- 2026-12-05：第 3b 阶段定时机（#78）：`engine_host::Stats::take_peaks`（一段时间内最长占用和最长等待），仙侣奇缘每分钟记一行 "world owner stats"。soak 16 个机器人 6 分钟：25 Hz 不丢帧，每秒约 1.1 万次租约，最长占用 11–26 ms。现在一个世界所有者够用，按地图拆暂不做，触发条件写在第 3 阶段。
- 2026-12-05：第 3a 阶段：全服经验（整点脚本的 `AddExpToAll`）不再向每个在线会话要提议（以前每人最多等 5 秒）：这一轮一次闸住所有有主人的角色，在一个世界任务里算好每人的经验，变了的行一次写完，再把同样的经验加到世界副本上、记下版本号，`StateUpdate`（升级时还有 `LevelUp`、升级特效和 `AttrUpdate`）走各自的 `messages` 邮箱。删除 `PrepareGlobalExperience` 和它的请求、提议类型。
- 2026-12-05：第 3a 阶段：全服给物品（任务脚本的 `GiveItemToAll`）不再向每个收件人的会话要提议：发起方一次闸住所有收件人（最多等 5 秒，和原来的提议超时一样），在一个世界任务里按原来收件人那边的检查和规则算好每人的物品（在线的放进背包，没有连接的排进拾取队列）和日志，和自己的行一起写完，再把每人算好的那份放回世界、记下版本号，背包更新和"物品栏已满"走各自的 `messages` 邮箱。`KeyHold::split` 让每个收件人各带自己的键。删除 `PrepareGlobalItem` 和它的请求、提议类型；`SourceConnectedPlayerOwner`、`SourceMapPlayerOwner` 不再带邮箱地址。
- 2026-12-05：第 3a 阶段：远程队友修改（任务脚本给队友加经验、金钱、声望、物品，改伴侣、婚姻、师徒等）不再向队友会话要提议：发起方逐个闸住队友（每人最多等 5 秒，没空出来的队友像原来没回应那样跳过），在世界任务里用原来队友那边的规则在队友的世界副本上算好改动（`plan_teammate_mutation_in`，空的拒绝仍是原版的静默不生效），和自己的行一起写完，再把算好的那份放回世界、记下版本号，任务快照、背包、金钱、声望、升级、属性和状态更新走队友的 `messages` 邮箱。删除 `PrepareTeammateMutation` 和它的请求、提议类型。
- 2026-12-05：第 3a 阶段：摆摊购买和面对面交易不再向对方会话要提议：买家（交易的发起方）闸住卖家（交易对方，最多等 5 秒，没空出来就是原来的"对方不可用"），在一个世界任务里检查对方那边原来检查的东西（交易会话还在、对方确认了），在两份世界副本上做购买或交换，两行一起写完，再把两份放回世界、记下对方的版本号，卖家的"卖出"（带买家名字）和背包、交易对方的"交易完成"和背包走对方的 `messages` 邮箱。删除 `PreparePurchase`、`PrepareDirectTrade` 和它们的请求、提议、提交类型。至此跨会话的提议往返只剩远程召回：它要对方会话换地图订阅和视野，等第 3c 阶段视野进所有者后再改。
- 2026-12-05：第 3c 阶段第一步：地图事件由世界投递。`MapInstance::broadcast` 给事件编号并排队，`engine_host::Owner` 新增 `after_each`（每个任务、tick、租约结束时在仍持有状态时运行），世界在每次访问结束时把排队的事件投到这张图上每个在线玩家的 `map_events` 邮箱（没人的图丢弃）；会话不再订阅每张图的 broadcast 通道，它的"订阅"变成 `MapSubscription`（图名和订阅时的事件编号），只转发订阅之后的事件，和原来通道订阅收到的完全一样，再经过原来的 `SessionVisibility` 过滤。每图的 broadcast 通道只剩测试观察用（`MapInstance::observe`，只在测试里编译）。下一步：`SessionVisibility` 进世界，让世界在投递时就按视野过滤（远程召回和玩家计时器进所有者都等这一步），再用 `engine-space` 的格子缩小候选人。
- 2026-12-05：第 3c 阶段第二步：会话的视野放进世界。`SessionView`（`SessionVisibility` 加 `MapSubscription`）在处理函数之间放在 `World::session_views` 里：处理客户端帧、计时器（闸住自己的键之后）和会话事件时，会话把它取出来，处理完放回去（`XlqySession::take_view` / `put_view`），所以世界在两次处理之间对它的修改就是会话的；会话进入游戏时先把初始视野放进去（替换之前的所有者留下的）。离线托管的角色也一样：托管任务开始时放进去，一秒计时器和会话事件前后取出、放回。处理函数放回时如果世界里已经有一份（处理期间世界把角色换到了别的地图），留世界那份。角色离开、交给离线托管或托管过期时一起删掉；这些删除都按会话令牌判断，被顶掉的旧会话离开时不会删掉新会话的视野。下一步：远程召回改成在世界里一次改完（重置对方的视野和订阅，`EnterMap` 走对方的邮箱），然后玩家计时器进所有者、用 `engine-space` 的格子缩小投递的候选人。
- 2026-12-05：第 3a / 3c 阶段：远程召回不再向对方会话要提议。发起方闸住对方（最多等 5 秒，没空出来就是原来的“对方不可用”），在一个世界任务里用世界那份检查原来由对方检查的东西（四种召回规则），存盘线程把两行一起写完，再在一个世界任务里把对方的世界副本和版本号换到目的地、把对方的视野和订阅换成目的地图的（对方的会话下一个处理函数取到），召回动作、`EnterMap` 和路径走对方的 `messages` 邮箱（会话先读这个邮箱再读地图事件，所以新地图的事件不会跑到 `EnterMap` 前面），原图和新图的旁观者照旧看到离开和出现。离线托管的角色一样能被召回。删除 `RemoteRecallSessionEvent::Prepare` 和提议、请求类型；跨会话的提议往返至此全部去掉。会话事件（地图事件除外）和离线托管的事件也闸住自己的键，别人在世界里的改动不会落在一个拿着旧副本的事件处理函数中间。
- 2026-12-05：第 3a 阶段：摆摊留言也不再问摊主的会话。原来买家看别人的摊位留言或留言时，把请求发到摊主会话的 `vending` 邮箱再等回复（没有超时，两个摊主同时看对方的留言会互相等死）。现在看留言直接读世界里摊主那份；留言时闸住摊主（最多等 5 秒，没空出来就是原来的“摊主不在”），在世界里改摊主那份、排队写它的行并让版本号一起前进，摊主的客户端从它的 `messages` 邮箱收到新的留言列表。`vending` 邮箱只剩这一个用途，连同 `VendingSessionEvent` 一起删掉；“对方有没有所有者”改用 `Mailboxes::has_owner`（战斗和远程邮箱只在有会话或离线托管时开着）。至此会话之间没有任何请求-应答往返，跨玩家的改动都在世界里完成。
- 2026-12-05：第 2d 阶段收尾：账号级在线表进引擎（`engine_session::online::Online`）。仙侣奇缘原来在 `World` 上有两张表（连着客户端的 `character_sessions` 和离线托管的 `managed_characters`），"角色已经在线""帐号已经在线"、令牌校验、托管交接和重连各自写一遍；现在是一张 `World::owners`，登录用 `claim`，令牌校验用 `owns`，重连用 `unpark`，改名用 `rekey`，整张表的账号检查用 `account_online`。demo-grid 的房间也换成它。行为不变。
- 2026-12-05：第 3 阶段完成标准之一：`world` 不再引用 `session`。原来世界代码有 8 处直接调用会话层：组队投影和过期（`expire_team_grace` 等）、删掉 NPC 时清玩家的目标、顶号记录 `RecentTakeovers`、自动换物的运行记录、世界 tick 里的任务入口和全服经验提交。现在组队投影、社交通知、顶号记录、换物记录放进 `world/` 的子模块，玩家目标清理放进独立的 `player_targets`，会话层从那里引用；全服经验仍是会话层的代码，由启动世界 tick 的一方通过 `TickHooks` 传进来（`session::tick_hooks`）。边界检查脚本新增一条：`world.rs` 和 `world/` 的非测试代码不能出现 `crate::session`。行为不变。
- 2026-12-05：第 3c 阶段收尾：新 crate `engine-sync`，`Known<K>` 记一个客户端被介绍过的实体。`engine_space::Interest` 每个观察者的集合和仙侣奇缘 `SessionVisibility` 的 `visible_ids` / `source_ids` 都换成它。按格缩小投递、每格只编码一次按测量暂缓，字段级复制标记不做（理由见第 3 阶段 3c）。第 3a、3c 阶段完成；3b 是扩容步骤，按测量暂缓。行为不变。
- 2026-12-05：第 2c-2 阶段：引擎命令表加 `OutOfPhase`，闸门 `lobby::gate` 统一处理阶段不对和没登记的命令（忽略或断开）。demo-grid 断开；仙侣奇缘先忽略：审计发现 Bevy 客户端会在大厅界面和自动重连期间发在线命令（细节见 2c-2 说明），等客户端加发送闸门、旧客户端更新后再改。行为不变。
- 2026-12-05：第 7 阶段：引擎拆到 [Shuozeli/realmkit](https://github.com/Shuozeli/realmkit)（用户同意新建公开仓库，名字我定）。`server/engine/*` 和 `server/examples/demo-game` 连同历史搬过去（`git filter-repo`），加上独立的 workspace、CI 和英文文档；原来在仙侣奇缘 JSON 棘轮测试里查引擎源码的两条（引擎源码不出现 JSON、连接泵只发二进制）搬成 `engine-net` 自己的测试。仙侣奇缘的服务端（`xlqy3-server`）和客户端（Bevy、WASM 门面）改成按 git 提交 `670770b` 依赖，Dockerfile 不再复制引擎目录，边界检查改为检查所有 `engine-*` 依赖都从 realmkit 来、提交一致，再加上原来的世界不引用会话一条。行为不变。
- 2026-12-05：强制旧客户端更新（用户定在下一次发版）：登录校验码 `LOGIN_VERSION`（原版的 `m_CheckCode`）在服务端和客户端都从 1 改成 2。0.8.25 及更早的客户端都带 1，登录和记住登录都会收到原版的"客户端版本已经过期，请更新客户端"，这是旧客户端本来就会显示的提示；从这一版起的客户端都说引擎信封。合并不等于上线：下一次发版时生效。引擎这边 realmkit 已经加了 `PlainLinks::Refuse`（给不说信封的连接回一条游戏自己的提示再断开），仙侣奇缘等测试客户端改成说信封后再用它去掉旧协议（第 4-3 步）。
- 2026-12-05：第 4-3 步（服务端）：仙侣奇缘的 WebSocket 入口改用 `PlainLinks::Refuse`：不说引擎信封的连接（都是 0.8.25 及更早的客户端）收到原版协议编码的"客户端版本已经过期，请更新客户端"，然后以 1008 断开，游戏代码看不到这条连接。测试客户端都改成说信封，和真的客户端一样：`tests/support/engine_ws.rs` 的 `EngineWs` 提供 `eng1` 子协议、用 `engine_wire::link::ClientLink` 封包、拆包和回 ping，`ProductionClient` 也一样；浏览器 E2E 用这一版构建的网页客户端。新的真服务器测试检查旧客户端收到提示并被断开。桌面本地的原始 TCP 通道不受影响（客户端和服务端同版打包）。
- 2026-12-05：第 2c-2 阶段（客户端）：Bevy 客户端（网页和原生）不再在连接进入世界之前发在线命令。`xlqy_wire::command_phase` 是客户端那份命令阶段表（登录、选角、任何阶段、在线，和服务端 `commands.rs` 一致），两个平台的 `send_bytes` / `try_send_bytes` 都先过 `runtime::send_gate`：在线命令只在"画面是游戏、没有在重连"时发出，新连接一开始就关上；登录、选角、ping 和记住登录的命令不受限。这一处挡住了审计里所有的发送途径（快捷键、走路和长按跑的计时器、下载完才发的切换语言、PK 退出倒计时）。游戏快捷键也只在游戏画面里生效，大厅里按 J 不会再让日志请求一直挂着。手机和网页伴侣客户端本来就只在进入世界后发在线命令。等旧客户端都更新以后，仙侣奇缘的命令表就可以改成 `OutOfPhase::Disconnect`。
- 2026-12-05：第 6 阶段：realmkit 新 crate `engine-client`（客户端的通用一半）：`phase::PhaseGate` 跟着连接走过登录、选角、进入世界，只放行这个阶段收的命令（命令属于哪个阶段由游戏按自己服务端的命令表分类，`CommandPhase`）；`reconnect::Backoff` / `Reconnect` 给出断线后每次重试前的等待。demo-grid 加了一个只用引擎的无界面客户端（`demo_game::client::DemoClient`：说信封、进入世界前不发在线命令、断线后按退避重连并重新登录），有三个真服务器测试。仙侣奇缘这边：`xlqy_wire::command_phase` 改用引擎的 `CommandPhase`，重连等待（0.5 秒起翻倍、最多 10 秒）改用引擎的 `Backoff`；realmkit 依赖升到 `619388f`。
- 2026-12-05：第 2c-2 阶段收尾：仙侣奇缘的命令表改成 `OutOfPhase::Disconnect`，阶段不对或没登记的命令断开连接。所有客户端都按阶段发命令了（Bevy 客户端靠发送闸门，手机和网页伴侣客户端靠当前连接的世界），更早的客户端登录时就被要求更新（`LOGIN_VERSION` 2）。新的真服务器测试：登录前发聊天，连接被断开。和强制更新一样，下一次发版时生效。
- 2026-12-05：0.8.26 发版上线（强制更新、引擎信封、阶段不对的命令断开都随它生效）；之后客户端去掉对旧服务端的回退：原生版不再不带子协议重连，网页版和 WASM 门面在握手没有选中 `eng1` 时断开并回到登录界面。第 4 阶段完成；第 3b 阶段是扩容步骤，从拆分清单移到"不属于拆分"一节。
