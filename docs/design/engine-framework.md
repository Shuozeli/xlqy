# 服务端引擎化：从仙侣奇缘服务端拆出通用 2D MMO 框架

状态：进行中（2026-12-02 开始）。用户要求：「我们能不能重构一下服务端，变得更通用一点，eventually 我们想做一个 game framework 出来」「写一下 doc，开始完整拆」。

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

## 3. 目标分层

```
server/
  engine/                      通用引擎（不认识仙侣奇缘）
    clock/      engine-clock      确定性时钟、tick 节拍（帧 / 秒 / 分钟）
    net/        engine-net        二进制帧、心跳与链路存活、延迟探测、断线原因、
                                  Origin 白名单、no-JSON 服务契约、优雅停机
    persist/    engine-persist    SQLite（WAL、busy timeout、0600 文件、版本化迁移）、
                                  版本化存档信封、账号与密码哈希、resume token、
                                  后台快照写盘（最新值覆盖 + 追加日志）
    space/      engine-space      2D 网格地图、通行与陷阱、移动校验、传送点、
                                  实体表、AOI 可见性
    sync/       engine-sync       按 AOI 过滤的快照和增量编码
    session/    engine-session    会话 actor、命令注册与分派、类型化效果、
                                  登录 / 重连 / 顶号 / 断线托管、会话 mailbox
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
2. 引擎 crate 之间单向：`clock` ← `net` / `persist` / `space` ← `sync` / `session` ← `engine`；`content` 和 `testkit` 只依赖下层。
3. 游戏层通过 `Game` trait 和注册接口接入，引擎永远不回调游戏的具体模块。
4. 引擎 crate 在定名之前一律 `publish = false`，crate 名用中性的 `engine-*` 前缀；对外名字在第 7 阶段定。

## 4. 核心抽象

### 4.1 `Game` trait

```rust
pub trait Game: Send + Sync + Sized + 'static {
    /// 存档里的角色（版本化信封里的 payload）。
    type Player: Serialize + DeserializeOwned + Clone + Send + Sync;
    /// 从游戏消息解码出的命令。
    type Command: Send;
    /// 跨会话事件（取代 World 里的 8 对 sender/receiver）。
    type Event: Send;
    /// 游戏自己的共享活状态（帮派、交易、队伍……）。
    type State: Send;
    /// 只读数据目录。
    type Data: Send + Sync;

    const SAVE_FORMAT: &'static str;
    const SAVE_VERSION: u32;
    /// 旧版本存档升级；未知版本必须报错（fail closed）。
    fn migrate_save(version: u32, save: &mut serde_json::Value) -> Result<()>;

    fn decode_command(kind: u16, payload: &[u8]) -> Result<Self::Command>;
    fn handle(ctx: &mut CommandCtx<'_, Self>, command: Self::Command) -> Result<()>;
    fn on_tick(ctx: &mut TickCtx<'_, Self>, tick: Tick);
    fn on_event(ctx: &mut CommandCtx<'_, Self>, event: Self::Event) -> Result<()>;
    fn on_login(ctx: &mut CommandCtx<'_, Self>) -> Result<()>;
    fn on_disconnect(ctx: &mut CommandCtx<'_, Self>);
}
```

`CommandCtx` 给出：本会话的 `Player`（可写）、引擎世界（实体、地图、AOI，可写）、游戏 `State`（可写）、`Data`（只读）、时钟，以及一个**效果队列**。处理函数不直接写网络帧，也不直接写盘。

### 4.2 类型化效果

```rust
pub enum Effect<G: Game> {
    Reply(OutMessage),                         // 回给本会话
    Send { to: SessionId, message: OutMessage },
    Broadcast { scope: Scope, message: OutMessage }, // Aoi / Map / Party / World
    Event { to: SessionId, event: G::Event },
    Persist(PersistRequest),                   // 由引擎在锁外执行
}
```

一条命令的事务顺序（沿用模块化文档 §5.5）：

1. 拿世界锁 → 调用 `handle` → 修改状态、收集效果 → 放锁。
2. 锁外执行 `Persist`（`spawn_blocking` 或后台写盘线程），需要"写成功才算数"的命令在写盘确认后才发回复。
3. 锁外发送消息和事件。

这样第 0 阶段修的"锁内写盘"从结构上消失，处理函数也能脱离网络单测：给一个状态、喂一串命令、检查状态和效果。时间线测试（受控时钟 + 命令序列 → 期望状态）就是这个能力的直接应用，而且每个测试有自己的世界，可以随便并行。

### 4.3 会话 actor

每个连接一个会话任务，持有本玩家的 `Player`，是它**唯一的写者**。世界里不再保存第二份玩家状态；别的系统需要读别人的公开信息时，读引擎实体表上的公开投影（位置、外观、名字等），由会话在每次命令后更新。这消除 `World.online` 和会话本地两份 `PlayerState`、111 处手动同步的问题。

会话的生命周期由引擎管理：登录、resume token 重连、顶号、断线后转托管（托管任务就是一个没有连接的会话 actor，`on_tick` 照常运行）。

### 4.4 引擎世界与游戏状态

现在的 `World` 拆成三块：

| 块 | 内容 | 锁 |
|---|---|---|
| `EngineWorld` | 地图实例、实体表、AOI、会话 mailbox | 世界锁 |
| `G::State` | 帮派、交易、队伍、邀请等游戏活状态 | 同一把世界锁（一条命令能原子地改两边） |
| `G::Data` | 物品、技能、商店、任务 IR……全部只读目录 | 不加锁：`Arc<G::Data>` |

进程级 `OnceLock` 全部并入 `G::Data`，测试可以各自构造。

### 4.5 实体

引擎拥有 `EntityId`、所在地图、坐标、朝向、移动状态、可见性；玩家、NPC、地面物品、宠物都是实体。游戏的其余数据挂在自己的结构里，用 `EntityId` 关联。移动校验和通行检查只看实体和地图，不再接收 `PlayerState`。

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

客户端是 Bevy，服务端改 `bevy_ecs` 会更像框架。但这需要重写 24 万行里的大部分世界逻辑，而且解决不了眼前的问题（依赖方向、锁内 IO、两份玩家状态）。本轮用 trait + 会话 actor + 类型化效果；第 3 阶段之后世界内部已经和游戏分开，再评估 `EngineWorld` 内部要不要换成 ECS，届时不影响游戏层接口。

## 5. 工作规则

1. 每个阶段拆成多个 PR，每个 PR：服务端全量测试（`cargo test --release --workspace --features xlqy3-server/test-world-harness`）全绿；动到会话、世界、存储或协议的 PR 额外跑全部真服务器 E2E（当前 79 个，见 [testing-and-verification](../architecture/testing-and-verification.md)）。
2. 先挪代码再改接口：纯搬迁的 PR 不改行为，改接口的 PR 不顺带搬家，方便审查和回滚。
3. 线上行为、存档格式和协议在第 4 阶段之前保持不变。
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

### 第 2 阶段：会话 actor 与类型化命令

现状（读 `ws.rs::game_loop` 得出）：一个约 700 行的 `tokio::select!`，事件源固定为：被顶号信号、客户端帧（带空闲超时）、会话通道、地图广播、6 个游戏计时器（普攻、技能、原版睡眠、屏幕淡入淡出、助手 tick、效果 tick，其中两个按墙钟、四个按模拟时钟）、心跳。每个分支直接调用 `crate::session::*`，处理函数拿 `(account, revision, player, world, storage, writer, …)`，自己写帧。

拆成五步，每步一个或几个 PR：

- **2a 会话驱动器**：新建 `engine-session`，提供通用的 `drive(link, handler)` 循环和 `SessionHandler` trait（`on_inbound`、`on_event`、`on_map_event`、`deadlines()` / `on_deadline(kind)`、`before_event`、`on_heartbeat`）。计时器统一成"各自声明时钟域（模拟 / 墙钟）和截止时间"，由驱动器按原来的优先顺序等待。仙侣奇缘的循环改写成 `XlqySession: SessionHandler`，行为不变。完成后 `ws.rs` 只剩握手、登录阶段和把连接交给驱动器。
- **2b 输出队列**：处理函数改为写进引擎的 `Outbox`（保序），由驱动器在处理结束后统一发送。先保持字节帧，再把 `Outbox` 的元素换成 `G::OutMessage`（类型化），最后加 `Send` / `Broadcast` / `Persist` 效果。注意：传输层（`ws::ChannelWriter`）把每次 `write` 当成一整帧（逐帧做多语言并作为一条 WebSocket 消息发出），所以 `Outbox` 必须逐帧保存、逐帧投递，不能拼成字节流。跨玩家提交（交易、摆摊、改名等）在处理函数里最多等对方会话 5 秒；这期间写出的帧会等处理结束才发出，顺序不变。
- **2c 命令注册表**：`handle_authenticated_input` 按命令族拆成处理模块，注册到表里；每个处理函数有进程内单测。
- **2d 生命周期进引擎**：登录、resume、顶号、托管、断线保存的流程搬进 `engine-session`，游戏只提供钩子（校验账号、加载/保存角色、上线/下线处理）。
- **2e 单份玩家状态**：会话 actor 是 `Player` 的唯一写者，`World.online` 改为实体公开投影。

原有的第 2 阶段要点：
- 把 `handle_authenticated_input`（约 1100 行的分派）改成注册表：每个命令族一个处理模块，返回效果，不再直接写帧。
- 引擎接管登录、重连、顶号、托管的生命周期；`ws.rs` 不再调用 `crate::session::`。
- 玩家状态只有会话一份，`World.online` 改为实体公开投影。
- 完成标准：`ws.rs` 对 `crate::session` 零引用；命令处理有进程内单测（不起网络）；第一批时间线测试并行运行。

### 第 3 阶段：拆 World

- `EngineWorld`（地图、实体、AOI、mailbox）、`G::State`、`G::Data` 三分。
- 8 对会话通道合并为一个 mailbox（`G::Event`）。
- 进程级 `OnceLock` 并入 `G::Data`。
- `passability` / `movement` / `snapshot` 改为只依赖实体和地图，搬进 `engine-space`、`engine-sync`。
- 完成标准：`world` 对 `session` 零反向引用；`engine-space`、`engine-sync` 不依赖游戏类型。

### 第 4 阶段：协议分层

- 新增 `engine.fbs`，仙侣奇缘消息装进 `GameMessage`；服务端和客户端同版切换，`LOGIN_VERSION` 递增。
- 完成标准：引擎只解析引擎消息；客户端和服务端的协议测试通过；浏览器 E2E 通过。

### 第 5 阶段：demo 游戏

- `server/examples/demo-game`：一张小地图、登录、移动、聊天、一种近战攻击、存档。只依赖 `engine*`。
- 它自己的时间线测试和一个真服务器 E2E 进 CI。
- 完成标准：demo 游戏零仙侣奇缘依赖，CI 通过。

### 第 6 阶段：客户端侧

- `client/crates` 里协议（wire）和核心逻辑（core）按同样的思路分出引擎部分，demo 游戏配一个最小客户端（可以是网页 Canvas）。

### 第 7 阶段：独立

- 定名，拆独立仓库，发布 crate；仙侣奇缘作为第一个使用者依赖它。

## 7. 风险

| 风险 | 应对 |
|---|---|
| 大规模搬迁和日常修 bug 冲突 | PR 小而频繁，合并后立即 rebase 其他分支；搬迁 PR 不改行为 |
| 第 2 阶段改动面最大（`session.rs` 2.5 万行） | 按命令族逐个迁移，旧分派和新注册表并存，直到最后一个命令迁完 |
| 协议分层需要客户端同版 | 放在第 4 阶段，和一次正常发版绑定 |
| 抽象被仙侣奇缘的假设污染 | demo 游戏是硬门槛；引擎边界检查进 CI |
| 性能回退（效果队列、额外的 Arc 克隆） | 第 2 阶段前后用现有的 soak 测试对比 tick 耗时和锁持有时间 |

## 8. 任务清单

- [x] 设计文档（本文）
- [x] 第 0 阶段：断线保存移出世界锁
- [x] 第 0 阶段：登录路径的存储与密码哈希放进 `spawn_blocking`
- [x] 第 1 阶段：workspace 加 `engine/` 成员与边界检查（`tools/check_engine_boundary.py`，CI 的 Python 任务里运行）
- [x] 第 1 阶段：`engine-clock`
- [x] 第 1 阶段：`engine-net`
- [x] 第 1 阶段：`engine-persist`（版本化信封移到第 2 阶段）
- [x] 第 2a 阶段：`engine-session` 会话驱动器，仙侣奇缘循环改为 `SessionHandler`（离线托管的循环在 2d 合并）
- [ ] 第 2b 阶段：`Outbox` 与类型化效果（`Outbox` 逐帧保序已完成；类型化消息与效果待做）
- [ ] 第 2c 阶段：命令注册表，命令族逐个迁移
- [ ] 第 2d 阶段：登录 / 重连 / 顶号 / 托管生命周期进引擎（第一步完成：连接管道 `engine_net::connection`）
- [ ] 第 2e 阶段：单份玩家状态
- [ ] 第 3 阶段：World 三分、mailbox、OnceLock 并入 `G::Data`
- [ ] 第 3 阶段：`engine-space`、`engine-sync`
- [ ] 第 4 阶段：`engine.fbs` 与客户端同版切换
- [ ] 第 5 阶段：demo 游戏进 CI（提前完成骨架：`server/examples/demo-game`，登录、聊天、网格移动、存档、心跳；随引擎扩展补地图 / AOI / 快照）
- [ ] 第 6 阶段：客户端侧引擎化
- [ ] 第 7 阶段：定名与独立

## 9. 进展记录

- 2026-12-02：本文完成（#11）。从 main `99ac7b3` 开始。
- 2026-12-02：第 0 阶段（#12）：断线保存在锁外写盘，登录路径的存储与密码哈希走 `spawn_blocking`。
- 2026-12-02：第 1 阶段（#13）：`engine-clock`、`engine-net`、`engine-persist` 和引擎边界检查。
- 2026-12-02：第 2a 阶段：`engine-session::drive` 接管在线玩家的事件循环；仙侣奇缘的各分支原样搬进 `ws/session_handler.rs` 的 `XlqySession`。离线托管（`session::run_managed_character`）还是自己的循环，2d 合并。
- 2026-12-02：第 2b 阶段第一步：处理函数写进 `engine_session::Outbox`（每次写入一帧），驱动器在每次调用后逐帧投递；处理函数不再接触连接。
- 2026-12-02：第 5 阶段提前：demo 游戏 demo-grid（`server/examples/demo-game`）只用 `engine-clock`、`engine-net`、`engine-persist`、`engine-session` 跑通登录、聊天、网格移动、SQLite 存档和心跳，4 个真服务器 WebSocket 测试进 CI。它逼出两处引擎接口：`engine_session::FrameSource`（驱动器接受任意帧来源，WebSocket 一条消息一帧）和 `FrameReader::into_messages`。边界检查扩展到 `server/examples/*`。
- 2026-12-02：第 2d 阶段第一步：连接管道进 `engine_net::connection`（`open` 启动 I/O 泵并给出逐帧写入器（可带逐帧变换，仙侣奇缘用它做多语言）、读取器和 `Link`；`Link::close` 礼貌关闭；`panic_message`）。`ws::handle_ws` 只剩准入检查和会话编排。
