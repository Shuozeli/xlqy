# 开源游戏服务端调研：状态归谁、玩家之间怎么互动

日期：2026-12-02。用途：给 [engine-framework.md](engine-framework.md) 的修订提供依据。本文是摘要，结论都附主要出处；看的是各项目 2026 年的主分支和官方文档。

调研要回答五个问题：

1. 并发模型：每个玩家一个循环、整个世界一个 tick，还是每张地图 / 每个房间一个执行者？游戏逻辑在哪里跑？
2. 玩家之间怎么互相影响：共享状态、消息、事务、效果？跨地图的操作（交易）怎么做？
3. AOI / 可见性和状态同步。
4. 引擎和游戏的边界：游戏要实现什么？
5. 登录、顶号、断线重连、存档。

## 1. 调研对象

| 项目 | 语言 | 唯一串行所有者 | tick | 维护状态 |
|---|---|---|---|---|
| [Skynet](https://github.com/cloudwu/skynet) | C + Lua | 服务（每用户一个 agent，每场景一个 scene 服务） | 无内建 tick，定时器 1/100 秒 | 活跃 |
| [Pomelo](https://github.com/NetEase/pomelo) / lordofpomelo | Node.js | area 进程，每张地图一个 | 100 ms | 2023 年归档 |
| [KBEngine](https://github.com/kbengine/kbengine) / BigWorld | C++ + Python | cell（空间）与 base，每进程一个脚本线程 | 10 Hz | KBEngine 2021 年后停更 |
| [TrinityCore](https://github.com/TrinityCore/TrinityCore) / [AzerothCore](https://github.com/azerothcore/azerothcore-wotlk) | C++ | 地图线程池里的每张地图 + 一个世界线程 | 地图约每 10 ms | 活跃 |
| [BrowserQuest](https://github.com/mozilla/BrowserQuest) | Node.js | 一个世界实例 | 20 ms 刷新 | 示例项目 |
| [Colyseus](https://github.com/colyseus/colyseus) | TypeScript | 房间 | 16.6 ms 模拟，50 ms 补丁 | 活跃 |
| [Nakama](https://github.com/heroiclabs/nakama) | Go | 对局（每个一个 goroutine） | 1–60 Hz | 活跃 |
| [SpacetimeDB](https://github.com/clockworklabs/SpacetimeDB) / BitCraft | Rust | 数据库（每个一个线程） | 调度表 | 活跃 |
| [Veloren](https://gitlab.com/veloren/veloren) | Rust（specs ECS） | 整个世界，一个 tick | 30 TPS | 活跃 |
| [Valence](https://github.com/valence-rs/valence) | Rust（Bevy ECS） | 整个世界，一个 tick | 20 TPS | 2025 年后提交稀少 |
| lightyear / [naia](https://github.com/naia-lib/naia) / [bevy_replicon](https://docs.rs/bevy_replicon) | Rust | 复制库，tick 由应用决定 | replicon 默认 64 Hz | 活跃 |

## 2. 结论

### 2.1 每块状态只有一个串行所有者

所有项目都给每块共享状态一个串行的所有者，所有者内部不加锁，跨边界的都是消息。没有一个让"连接级的代码锁住共享世界、改别的玩家"。

- Skynet 每个服务有私有消息队列，同一时刻只有一个工作线程处理它，服务内部不需要锁（[设计综述](https://blog.codingnow.com/2012/09/the_design_of_skynet.html)）。云风 2015 年的 MMO 建议：位置、血量、buff 这些交互数据放在场景服务里，战斗不需要跨服务消息（[基于 skynet 的 MMO 服务器设计](https://blog.codingnow.com/2015/04/skynet_mmo.html)）。
- TrinityCore 用"阶段"代替 actor：网络线程把包放进每会话的队列；地图线程池并行更新整张地图，世界线程在屏障上等，两者从不同时跑。每个 opcode 标明在哪里执行：移动、施法在地图线程，交易、邮件、聊天、组队在世界线程（[Opcodes.h](https://github.com/TrinityCore/TrinityCore/blob/master/src/server/game/Server/Protocol/Opcodes.h)、[MapManager.cpp](https://github.com/TrinityCore/TrinityCore/blob/master/src/server/game/Maps/MapManager.cpp)）。
- Nakama 每个对局一个 goroutine，用有界通道接收输入（[match_handler.go](https://github.com/heroiclabs/nakama/blob/HEAD/server/match_handler.go)）；SpacetimeDB 每个数据库一个线程，reducer 是短事务（[jobs.rs](https://github.com/clockworklabs/SpacetimeDB/blob/HEAD/crates/core/src/util/jobs.rs)）。
- Veloren、Valence 是一个同步 tick 跑整个世界，tokio 只在网络边缘；Valence 的每连接任务只读写包（[packet_io.rs](https://github.com/valence-rs/valence/blob/main/crates/valence_network/src/packet_io.rs)）。

我们现在是例外：每个玩家任务里跑游戏逻辑，而且都在一把 `tokio::Mutex<World>` 上排队，所以逻辑其实已经是串行的，却没有 tick 的确定顺序；NPC 任务也在抢同一把锁。tokio 文档对共享状态的建议同样是"起一个任务管理它，用消息通信"（[tokio Mutex](https://docs.rs/tokio/latest/tokio/sync/struct.Mutex.html)）。

### 2.2 每连接任务只管连接

留下来的每连接 actor 都只是连接端点和稳定地址：BigWorld 的 proxy（base 知道 cell 在哪，替它转发）、Skynet 的 `msgserver`、Valence 的读写任务、TrinityCore 的 `WorldSession` 队列。游戏状态在拥有空间的执行者那里。

### 2.3 跨所有者只有异步消息，没有跨所有者事务

所有者内部，玩家之间直接改内存，原子性来自串行（TrinityCore 的交易在世界线程里一次改两边背包，[TradeHandler.cpp](https://github.com/TrinityCore/TrinityCore/blob/master/src/server/game/Handlers/TradeHandler.cpp)）。跨所有者时，没有一个项目提供事务，只有四种做法：

| 做法 | 例子 |
|---|---|
| 放到同一个所有者里 | Skynet 把拍卖和摆摊放进专门的交易服务；TrinityCore 把跨地图的社交操作放在世界线程 |
| 托管 saga | BigWorld 推荐的交易方式：持久化的 Escrow 实体，每一步写库再确认（[Server Programming Guide §19](https://github.com/Monstrofil/bigworld_docs/blob/master/server_programming_guide.pdf)） |
| 事务性 outbox | BitCraft：在发送方事务里插入消息行，接收方按发送方记录最后处理的序号去重（[inter_module](https://github.com/clockworklabs/BitCraftPublic/blob/HEAD/BitCraftServer/packages/game/src/inter_module/mod.rs)） |
| 先写库，再通知 | TrinityCore 邮件：一次角色库事务，收件人在线时再通知（[MailHandler.cpp](https://github.com/TrinityCore/TrinityCore/blob/master/src/server/game/Handlers/MailHandler.cpp)） |

Skynet 的提醒：服务里 `skynet.call` 会让出执行，等待期间别的消息会改状态（[CriticalSection](https://github.com/cloudwu/skynet/wiki/CriticalSection)）。两个所有者互相等待就是这种情况。

效果模式最接近的是 Veloren：每种效果一个类型和一条事件总线，系统声明自己会发哪些效果，本地缓存、一次提交；之后的 Apply 阶段统一执行，执行中产生的效果留到下一 tick（[event.rs](https://gitlab.com/veloren/veloren/-/blob/master/common/src/event.rs)、[events/mod.rs](https://gitlab.com/veloren/veloren/-/blob/master/server/src/events/mod.rs)）。Nakama 把投递时机写在 API 里：`BroadcastMessage` 立即发，`BroadcastMessageDeferred` 等循环结束。

### 2.4 可见性是格子，慢比对、每 tick 刷新

- 2D 最常见的是格子：BrowserQuest 28×12 格的组，广播到 3×3 邻组加上门连通的组（[map.js](https://github.com/mozilla/BrowserQuest/blob/master/server/js/map.js)）；Pomelo 的 tower AOI；Veloren 512 格的区域，带两种滞回（[region.rs](https://gitlab.com/veloren/veloren/-/blob/master/common/src/region.rs)）。BigWorld / KBEngine 用按轴排序的链表加范围触发器。
- 两个节奏：成员关系慢慢比对（TrinityCore 每个玩家记"客户端已知的对象"，默认每秒比对一次，[GridNotifiers.cpp](https://github.com/TrinityCore/TrinityCore/blob/master/src/server/game/Grids/Notifiers/GridNotifiers.cpp)）；增量每 tick 从脏集合刷出，每张地图每 tick 每个玩家一个包。
- 编码一次：Veloren 每个区域的同步包只序列化一次，相同字节发给所有订阅者（[entity_sync.rs](https://gitlab.com/veloren/veloren/-/blob/master/server/src/sys/entity_sync.rs)）；Colyseus 共享变化编码一次，再附加每个视图的增量。
- 发什么由声明决定：BigWorld / KBEngine 的每个属性带复制标记（[entitydef](https://kbengine.github.io/docs/programming/entitydef.html)）。
- 我们的每地图 tokio broadcast 通道：满了覆盖最旧的消息，慢的接收方收到 `Lagged` 后事件就丢了（[tokio broadcast](https://docs.rs/tokio/latest/tokio/sync/broadcast/index.html)）；而且每个事件到达地图上每个玩家任务，再各自过滤。

### 2.5 断线是"分离连接"，不是"下线"

- 顶号是引擎机制加游戏策略：BigWorld 的 `onLogOnAttempt` 返回 ACCEPT / REJECT / WAIT_FOR_DESTROY，等待最多 5 秒；KBEngine 接受时踢掉旧连接、把活实体绑到新连接、重发完整状态（[baseapp.cpp](https://github.com/kbengine/kbengine/blob/master/kbe/src/server/baseapp/baseapp.cpp)）。
- AzerothCore 意外断线后角色作为"离线会话"留在世界里 60 秒，同一角色再登录时把活的 `Player` 移到新会话（[WorldSessionMgr.cpp](https://github.com/azerothcore/azerothcore-wotlk/blob/master/src/server/game/Server/WorldSessionMgr.cpp)）。Pomelo 和 BrowserQuest 把断线当下线，是反例。
- 存档：普遍是后台快照加下线时保存。Veloren 是 SQLite 的好样板：一个写线程每 10 秒批量提交，一个只读加载连接，写失败就断开所有客户端保护数据（[character_updater.rs](https://gitlab.com/veloren/veloren/-/blob/master/server/src/persistence/character_updater.rs)）。它记录了待写的下线保存，但没找到"重新登录要等这次保存"的调用方，这正是我们第 0 阶段处理过的竞争。

## 3. 方案对比与决定

| 方案 | 形状 | 最接近的先例 | 代价 |
|---|---|---|---|
| A 现状 | 玩家任务在一把世界锁下跑逻辑 | Skynet 反对的"全放一个服务" | 串行却无确定顺序；两份玩家状态；broadcast 丢消息 |
| B 原 2e | 会话是 `Player` 唯一写者，世界放公开投影 | 没有场景所有者的 Skynet agent | 每次交易都跨 actor 互等；投影手工同步 |
| C base/cell | 会话管私有状态，地图管空间状态 | BigWorld、KBEngine、Skynet 2015 | 每个字段都要分类；为多进程集群设计 |
| D 一个世界 tick | 一个所有者跑所有地图，会话只做 I/O | TrinityCore、Veloren、Valence | 全局阶段是上限 |
| E 地图任务 + realm 任务 | 每张地图一个任务，realm 管帮派 / 队伍 / 好友 / 聊天 | Pomelo area、Nakama 对局、Colyseus 房间、BitCraft 区域 | 热点地图只用一个核；切图是交接；跨图操作要协议 |

决定：以 E 为目标，经过 D 的单所有者形态（3a）过去。3a 基本不减少并行度，因为逻辑本来就在世界锁上串行。仙侣奇缘里玩家之间的物品转移（面对面交易、摆摊）都要求同图同屏，所以 E 不需要跨地图事务。具体改动见 [engine-framework.md](engine-framework.md) §4.3、§4.4、§4.9、§4.10 和第 3 阶段。

## 4. 不做的事

- BigWorld 式无缝分 cell 和 ghost：KBEngine 自己也没做（[issue #394](https://github.com/kbengine/kbengine/issues/394)）。
- 全局的交易单例：BigWorld 文档明确警告它会成为热点。
- 在模拟执行者上调用数据库（[TrinityCore#24356](https://github.com/TrinityCore/TrinityCore/issues/24356)：世界线程上的同步加载导致更新耗时尖峰）。
- 代码热替换：Skynet 说清缓存式热更新"不完整"（[CodeCache](https://github.com/cloudwu/skynet/wiki/CodeCache)）。
- 把各 crate 藏起来的厚框架：Skynet 的 snax 现在"不推荐使用"（[Snax](https://github.com/cloudwu/skynet/wiki/Snax)）。
- `async` 的游戏处理函数：SpacetimeDB 的 reducer 不能做网络 I/O，BigWorld 禁止后台线程碰实体。

## 5. 没有答案的问题

- 没有任何来源给出一个 Rust 地图执行者每个核能带多少玩家。Pomelo 2013 年在 8 核虚拟机上测到一个 area 约 486 个战斗角色或 800 个走动角色，只能作量级参考。3b 之前用我们自己的 soak 测试量。
