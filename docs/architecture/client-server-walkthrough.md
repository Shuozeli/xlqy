# 客户端与服务端走读：一帧画面、一个动作、一次技能

写给第一次读这套代码、以后要拿它做别的游戏的人。内容按 main `fb882c6`
和 XLQY 锁定的 realmkit 版本 `6e7492c` 核对过。路径都相对仓库根目录；
行号变得快，所以这里只写文件和函数名。

先记住三条：

1. **服务端说了算。** 伤害、命中、冷却、死亡、掉落都在服务端算。客户端只做两件事：
   把玩家的意图发出去，把服务端的结果画出来。客户端只对自己的英雄做"预测"
   （先走、先摆动作），服务端拒绝时再拉回来。
2. **线上只走 FlatBuffers 二进制，不走 JSON。** 外面再包一层 realmkit 引擎的
   `ENG1` 信封（见仓库根目录 `AGENTS.md` 的 no-JSON 规则）。
3. **很多细节照原版来。** 40 ms 一帧、800×600 画面、深度排序规则、投射物几何……
   代码注释里的 `KmNpc.cpp`、`KmMagic` 等就是原版客户端对应的位置。这些是 XLQY
   特有的，换游戏时要换掉。

## 0. 全局分层

```text
玩家按键 / 点击
  │
  ▼
客户端  client/（Bevy；WASM 进浏览器，Electron 做桌面）
  · 输入 → 命令队列 Actions → ws_send 编码成 C2s 消息
  · 收包（在 JS 回调里，不在 Bevy 帧里）→ 拆 ENG1 信封 → decode_s2c
    → 改 WorldSnapshot（一份普通的 Rust 结构）
  · 每帧：本地移动预测 → 动作 / 特效状态 → 把 WorldSnapshot 画成精灵
  · 界面用 egui，画在第二个相机上
  │
  │  WebSocket 二进制，子协议 eng1
  │  ENG1 Frame { GameMessage { 一个或多个 C2s/S2c 包 } | Ping | Pong }
  ▼
服务端  server/
  · 每个连接一个会话任务（engine_session::drive）：收包 → 校验 → 借用 World 改状态
  · 一个 World（所有地图 + 在线玩家），由 engine_host::Owner 管，同一时刻只有一个人在改
  · World 的 tick：40 ms 一帧走怪；1 s 一次怪物 AI / 复活 / 脚本
  · 改完后：地图事件 → 发给同图每个会话 → 各自按视野过滤 → 发给客户端
  · 存档：SQLite，后台线程写
  │
  ▼
realmkit（通用引擎库，github.com/Shuozeli/realmkit）
  · engine-net 连接与心跳   · engine-wire ENG1 信封   · engine-session 会话循环/登录/顶号
  · engine-host 状态所有者/借用/tick   · engine-persist SQLite/后台写/密码/续期令牌
  · engine-clock 时钟与节拍   · engine-sync 已告知集合   · engine-space 网格视野（XLQY 未用）
  · engine-client 命令阶段/重连退避
```

手机版（`mobile/`，WebGL2 + Preact）和网页伴侣（`web-companion/`，React + Mantine）
是另外两个客户端。它们共用 `client/crates/web-facade` 编出的 WASM 游戏逻辑，
连同一个服务端。本文讲的"客户端"指 `client/` 下的 Bevy 客户端。

## 1. 连接与协议

- WebSocket 子协议 `eng1`。不带 `eng1` 的连接会被服务端拒绝（`PlainLinks::Refuse`，
  在 `server/crates/server/src/ws.rs`）。
- 外层是 realmkit `engine-wire` 的 `Frame { GameMessage{payload} | Ping | Pong }`，
  文件标识 `ENG1`。
- 内层是 XLQY 的 `C2sWrapper` / `S2cWrapper`（`schema/protocol/wrapper.fbs`，
  带长度前缀）。一个 `GameMessage` 里可以连着放好几个包，客户端用
  `xlqy_wire::split_frames` 拆开。
- 代码生成：`build_support/flatc.rs`。服务端（`server/crates/shared/build.rs`）和
  客户端（`client/crates/wire/build.rs`）各自从同一套 `schema/protocol/*.fbs`
  生成一份。服务端另有手写的 `C2sMsg` / `S2cMsg`（`server/crates/shared/src/models.rs`）
  和互转代码（`server/crates/shared/src/encode.rs`）。
- 登录版本 `LOGIN_VERSION`（现在是 4，见[背包与仓库扩容迁移计划](../bag-1000-migration.md)）在 `server/crates/shared/src/lib.rs` 和
  `client/crates/wire/src/lib.rs` 各写了一份，改的时候两边一起改。

## 2. 服务端怎么运转

### 2.1 启动

`main.rs` → `runtime::run_server`：

1. 加载 `data/` 下所有目录（物品、技能、地图、NPC、任务……），任何一项不合法就拒绝启动；
2. 建 SQLite 表；
3. 建 `World`，交给 `world::share` 包进 `engine_host::Owner`；
4. 启动 `world::tick_loop`；
5. 起 axum 路由，`/ws` 挂在 realmkit 的 `engine_net::endpoint::route(XlqyEndpoint)` 上。

### 2.2 一个玩家一个会话任务

- 每个连接有 realmkit 的收发任务，加一个会话任务，跑
  `engine_session::drive(XlqySession, …)`。
- `drive` 是一个有优先级的事件循环：顶号 > 客户端来包 > 邮箱 > 地图事件 > 计时器 >
  空闲 > 心跳。连续处理 8 个来包或事件后，到期的心跳和计时器先跑，所以地图再热闹，
  助手和效果计时也不会停。
- 一轮最多取 64 个地图事件（`MAP_EVENT_BATCH`），在一次世界租用里处理完。
- `XlqySession`（`server/crates/server/src/ws/session_handler.rs`）实现 realmkit 的
  `SessionHandler`：`on_frame`（客户端来包）、`on_event`（邮箱）、`on_map_event`、
  `on_timer` 等。
- 每个会话自己带 6 个计时器：普攻、技能、打坐、黑屏淡入淡出、助手（100 ms）、
  效果（1 s，buff 计时和回血回蓝）。

### 2.3 一个 World，大家轮流改

- `World`（`server/crates/server/src/world.rs`）装着所有地图实例、在线玩家 `online`、
  队伍、帮派、邮箱等。
- 它在 `engine_host::Owner<World, String>` 后面。会话要改游戏状态就 `lease()` 借过来，
  改完归还。本质上是一把排队公平的 tokio Mutex，全服同一时刻只有一个会话在改 World。
- 还没有"每张地图一个所有者"（`docs/design/engine-framework.md` 阶段 3b，推迟了）。
  在线人数多了，这把锁会是瓶颈。
- 会话里那份 `PlayerState` 是缓存，权威数据在 `World.online`。

### 2.4 世界 tick

`world::tick_loop`，40 ms 一帧（25 Hz）：

- 每帧：怪物移动。
- 每秒一次 `decision_tick_in`：怪物找目标和 AI、延迟结算的怪物攻击、召唤物、PK 伤害、
  组队宽限；每 10 秒处理怪物和地上物品的生命周期（复活、尸体）；副本、试炼；
  每分钟脚本和每日重置。
- 跟存储有关的慢活交给辅助任务，tick 不等数据库。

### 2.5 玩家之间怎么互相影响

三条路：

1. **借着 World 直接改**，比如打怪扣血。
2. **邮箱。** 每个在线玩家有 8 条类型化通道（`server/crates/server/src/world/mailboxes.rs`）：
   被怪打、战斗事件、金币、召回、好友、消息、存储结果、地图事件。比如给别人加 buff、
   给其他参与者发击杀奖励，都走邮箱。
3. **地图事件。** `MapInstance::broadcast` 先把事件排进这张图的待发列表；每次归还 World
   时，`World::deliver_map_events` 发给这张图上的每个在线玩家；每个会话再按视野过滤。

### 2.6 视野：谁能看到谁

- 进图时依次发：`EnterMap`（带上看得见的 NPC 和地上物品）→ `S2cWorldSnapshot` 基线 →
  附近有玩家或地上有东西时再发一次 `NpcVisibility`（`ws/login_nearby.rs`）→ 状态、属性、背包、技能等。
  客户端以基线为准，基线里没有附近玩家的帮派和地上物品，旧客户端也不读其中的摊位，所以要补这一次。
- 之后只发增量事件：`NpcSpawned` / `NpcChanged` / `NpcDespawned` / `NpcUpdate`、
  `ActorMotionPlan` 等。
- 过滤在 `SessionVisibility::filter_map_event`（`world.rs`）。它用 realmkit 的
  `engine_sync::Known` 记录"已经告诉这个客户端的实体"。视野框 `ClientView` 是
  1024×768（`world/client_view.rs`）。走出半个视野后，重发一次完整的附近列表
  `NpcVisibility`。
- 没有定时全量快照。realmkit 的网格视野 `engine-space` XLQY 还没用。

### 2.7 登录、顶号、存档

- **登录**：`XlqyLobby`（`ws.rs`）跑在 realmkit 的 `lobby::run` 上。顺序：检查
  `LOGIN_VERSION` → 语言和账号名 → Argon2 校验密码 → `take_over_account` 顶号
  （宽限 1 s，再强制 1 s）。断线重连用 `C2sResume` 加续期令牌。
- **顶号**：旧连接收到 `Kick` 离开。角色在世界里无连接保留 60 s，新登录直接接上，
  不重新读库。停服（SIGTERM）时 `restart::save_everyone` 存所有人。
- **存档**：只用 SQLite（`--storage-url` / `XLQY_STORAGE_URL`）。角色存成 JSON 存档信封
  `xlqy3-player` v12，加 revision。状态一变就把快照交给后台写线程；交易、摆摊、改名
  这类跨玩家操作走带版本检查的提交；下线和停服时全部保存。没有定时自动存档。

### 2.8 游戏内容数据

- `data/` 下是 JSON 声明和编译好的 FlatBuffers：`data/items/catalogue.fbs`、
  `data/skills/catalogue.fbs`、`data/maps/*.xmap`。
- 编译器在 `server/tools/catalogue-compiler` 和 `server/tools/map-compiler`。
- 启动时全部加载成类型化结构，放进只读的 `Arc<GameData>`。
- 给客户端的目录（技能定义等）按语言预先导出成静态 `.fbs`；客户端手里的哈希一致就不再发。

## 3. 客户端怎么画出一帧

### 3.1 最关键的一点：游戏状态不在 ECS 里

Bevy 是 ECS 引擎（实体-组件-系统），但 XLQY 没把游戏世界做成 ECS 实体：

- 世界状态是一份普通 Rust 结构 `WorldSnapshot`（`client/crates/core/src/world.rs`），
  放在全局 Mutex `FBS_WORLD` 里（`client/src/runtime/inbox/world_store.rs`）。
- 玩家、怪、NPC、宠物、尸体、地上物品都是 `Entity`，用 `kind` 字符串区分。

每帧 `sync_world_visuals` 把这份状态"投影"成一次性的 Bevy 精灵。管这件事的是
`WorldVisualRegistry`（`client/src/game_render/mod.rs`）：

1. `begin()`；
2. 画到的每样东西用字符串 key `upsert`，比如 `actor.{id}.sprite`、
   `map.tile.{行}.{列}`、`vfx.{施法}.{阶段}.{段}`；外观没变就不动；
3. `finish()` 把这一帧没画到的 key 全部删掉。

所以实体离开视野，或被服务端删掉，画面上会自动消失，不用写"删精灵"的代码，
状态和画面也不会对不上。这和原版每帧重画的思路一致。

### 3.2 收包不在 Bevy 帧里

浏览器里，WebSocket 的 `onmessage` 回调（`client/src/platform/web/mod.rs`）直接：
拆 ENG1 信封 → `split_frames` → `decode_s2c` → `apply_s2c_to_world` 改 `FBS_WORLD`。

需要按帧处理的东西（地图资源、移动计划、技能表现、普攻结果……）放进全局收件箱队列
（`client/src/runtime/inbox/queues.rs`），由 Bevy 系统每帧取出。桌面原生版在
`client/src/platform/native/` 有同样的一套。

### 3.3 一帧的顺序

完整顺序固定在 `client/src/game_render/frame_schedule/schedule_snapshot.txt`，有测试锁住。

1. **PreUpdate**：`advance_render_timeline` 定本帧时间；各种"准备"状态机前进。
2. **Update，网络与界面**：`session_state_system` → `ws_drain`（服务器时钟、移动计划、
   移动结果、地图资源）→ 控制台 → `ui_state_system`。
3. **移动**（`WorldFrameSet::Movement`）：`walk_system`（本地英雄按 40 ms 一格预测
   行走，发 Run / Stand）→ `camera_system`。
4. **动作**（`ActorAction`）：`advance_actor_action`（本地攻击动作）→
   `advance_vfx`（技能特效状态机）→ 地图物件动画、天气。
5. **投影**（`Projection`）：`sync_world_visuals`：远端移动插值 → 视野裁剪 →
   画家排序定 z → 画地图、角色、特效、标记 → `finish` 删掉过期精灵。之后 `ws_send`
   把这一帧攒下的命令编码发出。
6. **PostUpdate**：egui 画界面；新加载的图片裁成可见框。
7. **Last**：按字节 LRU 淘汰图片缓存。
8. **渲染**：世界相机（order 0）按 z 画精灵，界面相机（order 1，透明底）叠在上面。

### 3.4 地图

- 地图资源是预编译的 `S2cMapResource` 包，从静态资源地址下载（不是从游戏服务器）。
  `MapGrid::apply_resource`（`client/src/movement_sync/map_grid.rs`）存瓦片、
  地面物件、场景物件和阻挡格。
- 绘制在 `client/src/game_render/map/mod.rs`：底色 z=-900，瓦片 z=-800，
  地面物件 z≈-700，场景物件和角色一起参与排序。
- **深度排序**：场景物件、角色（按脚底点）、传送门都变成 `SourceQuad`，用原版的比较规则
  `KmQuad::Compare` 做插入排序（`client/src/game_render/scene_order/`），
  z = 名次 × 0.01。血条 +8/+9，名字 +10，伤害数字 z=100。
- **相机**：Bevy 相机本身不动，每个精灵按 `(世界坐标 − 相机) × 缩放` 摆放（y 翻转）。
  相机跟随用原版 MoveMap 的追赶加平滑（`client/src/movement_sync/camera.rs`）。

### 3.5 素材

- 自定义资源读取器处理 `xlqy://` 地址（`client/src/platform/web/package_source/`）：
  从 `{资源地址}/assets/...` 取包文件（Electron 从本地磁盘取），每帧最多花 4 ms 解码，
  解码后的图集放进 96 MiB 缓存。
- 图片只留 GPU 副本（`RENDER_WORLD`），上传后丢掉 CPU 像素。
- 新图片第一次上传前，裁成可见像素框加 1 像素透明边（`client/src/game_render/image_crop/`），
  再改精灵的尺寸和锚点，让它落在原位置。画图代码仍按完整画布描述，不用关心裁剪。
  图集（`/sheets/`）、瓦片、界面图片不裁。
- 图片缓存按 GPU 字节做 LRU，预算 64 MiB（`client/src/game_render/image_cache.rs`）。

## 4. 动作是怎么做的

### 4.1 一个动作就是一组帧

角色外观是一个精灵描述 `Sprite`，每个动作是一个 `SpriteAction`
（`client/crates/core/src/world.rs`），包括：

- 帧尺寸 `fw`/`fh`、中心点 `cx`/`cy`；
- 方向数 `dirs`、每个方向的帧数 `frames`、每帧毫秒 `frame_ms`；
- 图集位置；
- `extra`：装备外观字符串。

描述数据由服务端离线从素材清单生成（`data/sprites/actor_sprites.json`，见
`server/crates/server/src/snapshot/sprite_catalogue.rs`），随快照和目录发给客户端。

例外：其他玩家（`NpcView`）用的是写死在 `client/crates/wire/src/decode.rs`
`entity_from_npc_view` 里的玩家描述：8 个方向，站立 10 帧 × 160 ms，
跑步 / 攻01 / 攻02 / 法术 / 死亡 10 帧 × 80 ms。

动作名直接用中文：站立、跑步、攻01、攻02、法术、死亡、打坐、骑站、骑行、跳跃、
采矿、采集，怪物攻击叫"攻击"。

### 4.2 播哪一帧

`xlqy_core::select_frame(已过毫秒, 帧数, 每帧毫秒, 循环或一次)`
（`client/crates/core/src/animation.rs`），每帧最少 40 ms。

- 站立、跑步、骑站、骑行、跳跃：从进入这个状态起循环。
- 攻击：播一次。
- 死亡和远端的法术：播一次，停在最后一帧。
- 方向按描述里的 `dirs` 取模。

### 4.3 谁决定播哪个动作

| 角色 | 谁决定 | 怎么决定 |
|---|---|---|
| 自己的英雄 | 客户端状态机 + 预测 | `pose_clock::local_action` 按优先级选：死亡 > 打坐（摆摊）> 跑步/骑行 > 骑站 > 施法准备动作 > 一次性动作（攻击）> 站立。点怪时先预测挥刀（`client/src/game_render/local_swing/`），服务端拒绝就取消。 |
| 其他玩家、怪、NPC | 服务端 | 服务端发来实体的 `state` 码，`remote_action::projection::select` 翻成动作：2 跑步、3 打坐、4/5 骑站/骑行、6 跳跃、7 攻击（怪）、8 死亡、9/10 采矿/采集、13 法术（玩家）或攻击（怪）。普攻和施法这种一次性动作，由 `OneShotClips` 根据战斗结果补播。 |

### 4.4 装备、武器、坐骑

不是叠几个精灵，而是在 CPU 上按（动作，方向，帧，衣服，武器）把衣服、武器、影子、
武器特效按原版图层顺序合成一张帧图（`client/src/platform/package_assets/`、
`frames/player/`）。骑乘时人和坐骑合成在同一张图里。图层顺序由 `client/build.rs`
从素材清单和 `data/items/mounts.json` 生成。衣服光效是单独一个精灵；脚下阴影单独画。

### 4.5 移动怎么显示

- **自己**：本地预测（`client/crates/movement`，40 ms 一格，本地寻路），发
  `C2sRun` / `C2sMove` / `C2sStand`。服务端用 `MoveResult` 拒绝时拉回。
  两格之间做插值。
- **别人**，按优先级：跳跃回放 > 服务端发来的路径计划（按时间采样）> 向服务端请求的
  同伴路径 > 1 秒线性插值到最新位置（跳得太远就直接瞬移）。
- 注意：`docs/movement-protocol-v2.md` 写的 `C2sMoveCommand` 现在没在线上用。

## 5. 一次技能的完整旅程

场景：玩家 A 按 F3，对怪物 M 放一个火球类飞行技能；玩家 B 在旁边看。

1. **A 的客户端：按键变成意图。** F3 → `UiEvent::QuickSkill` → 命令队列。
   - `ws_send` 发之前只检查：是否眩晕或免疫、是否在跳、是否正在施法、是否正沿路径跑
     （原版规则：跑动中按技能，先停在下一个点，不放）。
   - 选目标：鼠标悬停的角色 > 锁定目标 > 鼠标位置。
   - Bevy 客户端**不检查蓝、距离、冷却**。冷却中照样发，由服务端拒绝；冷却只决定要不要
     本地预测"法术"动作。完整的本地检查 `check_cast`
     （`client/crates/movement/src/cast/gate.rs`）只有手机版和网页伴侣（经 web-facade）在用。
2. **发包。** `C2sUseSkill { skill_id, target_id, target_x, target_y, client_action_id, … }`
   （`schema/protocol/protocol.fbs`）→ 包进 `C2sWrapper` → 包进 ENG1 信封。
   普攻是 `C2sAttack { target_id, forced, dest_x, dest_y }`。
3. **A 的服务端会话：校验。** `on_frame` → `decode_c2s` → `handle_msg_inner` 的
   UseSkill 分支（`server/crates/server/src/session.rs`），借着 World 按顺序检查：
   1. 状态：死亡、变身、骑乘、打坐、眩晕；
   2. 每秒最多 2 次；
   3. 技能存在、在快捷栏上、等级存在、能放；
   4. 是否正在放别的技能；
   5. 冷却；
   6. 职业；
   7. 蓝、体力、血、怒；
   8. 所需道具；
   9. 目标：敌人要活着，并在 400×300 范围内。

   不通过就回 `ActionResult` Rejected，附上原因。
4. **接受。** A 停下、面向目标，状态设为法术（13）；建 `PendingSkillCast`
   （准备完成时间 = 现在 + 施法延迟，外加随机几何种子）；A 收到 `ActionResult` Accepted。
   有施法时间就再发 `SkillPresentation Preparing`，客户端显示施法条。
5. **释放。** 没有施法时间就立刻释放；有就等 A 会话的技能计时器到点，调
   `release_source_skill`：
   - 再校验一遍，扣蓝和道具，设冷却，开始 240 ms 法术收尾；
   - 每个视觉物体发一条 `SkillPresentation Released`；
   - 伤害类技能用 `source_impact_schedule`（`server/crates/server/src/skills.rs`）按原版几何
     提前算好每个物体在每个 40 ms 帧的位置。0 延迟的立刻结算，其余放进
     `pending_skill_impacts`。
6. **飞行。服务端没有"飞行物实体"。** A 的技能计时器每次到点就调
   `apply_source_skill_impact`，对每一步检查路径上有没有活着的阻挡（怪、对话 NPC、
   任务物件）：
   - 碰到的第一个让物体结束并爆炸，能打的才算伤害；
   - 撞到地图障碍，就在障碍处爆；
   - 飞到最远没碰到东西，就静静消失，不爆（以前会在目标点爆，是 PR #21 修的）。

   结束时发 `SkillPresentation Retired { 结束点, explode }`。
7. **伤害。** `combat::process_attack` → `xlqy3_shared::formulas::resolve_damage`
   （`server/crates/shared/src/formulas.rs`）。debuff 走 `effects::apply_npc_skill`。
8. **广播。** 先提交（保存玩家行，失败就回滚），再发布：
   - 给 A 自己的消息直接进 A 的发件箱；
   - 给别人的进 `MapInstance::broadcast`，归还 World 时发给同图每个人；
   - B 的会话过滤一遍（B 认识 A，才收 A 的施法和结果），再发给 B。
9. **B 的客户端：播放。**
   - 收到 A 的 `NpcChanged`（状态 13）→ A 播"法术"。
   - 收到 `Released` → 特效状态机 `SkillVfxMachine`
     （`client/crates/core/src/skill_presentation/machine.rs`）开始"起手"和"飞行"两段。
     飞行轨迹是客户端根据服务端给的起点、终点和种子自己算的。
   - 收到 `Retired(explode=true)` → 停止飞行，在结束点播"爆炸"段和音效。
   - 收到 `NpcUpdate` → M 的血量下降，血条变短。**飘字是客户端比较前后两帧的血量算出来的**，
     不读伤害消息（`client/src/game_render/hurt_numbers/`）。
   - M 死了：`NpcDied`（状态 8，播死亡并停在最后一帧，然后尸体淡出；最后一击的数字用
     `life_before_death`）→ `FloorItem` 出现掉落。
10. **结算。** 同图所有参与者分经验，掉落归伤害最高的人。A 收到 `StateUpdate`、
    `AttrUpdate`，可能还有 `LevelUp`；其他参与者通过邮箱拿奖励。240 ms 后 A 回到站立。
    冷却由 A 的 1 秒效果计时器倒数，用 `SkillList` 推送。

**普攻的时间线**（常量在 `session.rs`）：接受后随机选攻01或攻02，立刻广播 →
560 ms 后结算命中、未中或击杀 → 动画 800 ms 加恢复 600 ms 后才能下一刀。
对怪的物理伤害每秒最多一次。

**技能数据从哪来：**

- **规则数据**：`data/skills/<职业>/*.json`，每个技能一个文件。顶层有功能、目标、移动码、
  伤害上限、范围；每级有消耗、攻击、效果、冷却、施法延迟、飞行速度、最远距离等。
  → `catalogue-compiler` → `data/skills/catalogue.fbs` → 服务端 `SkillCatalogue`。
  客户端通过 `S2cCatalogue.skill_defs` 拿到同一份定义。
- **视觉数据**：`client/assets/skills/manifest.json`（原版美术，私有，不在公开仓库）→
  `client/build.rs` 编译成内嵌的 `ui_skills.json`。每个技能有移动码、位置、是否跟随、
  飞行速度、最远距离，以及起手、飞行、爆炸三段（帧、尺寸、中心、方向、每帧毫秒、音效）。
- 两边只靠 `skill_id` 对上。
- 服务端战斗代码现在仍按旧的 `func` / `move_code` 字符串分支。
  `docs/skill-system-taxonomy.md` 里的类型化技能计划已经加载和校验，但战斗代码还没用。

## 6. 拿去做别的游戏

### 6.1 可以直接用

realmkit 的 9 个 crate（锁定一个版本）。入门看 realmkit 仓库里的 `examples/demo-game`
（一个只靠引擎写的小游戏）和 `docs/codelabs.md`。

游戏要实现的接口（realmkit `6e7492c`）：

- `engine_net::endpoint::Endpoint`：`admit`（检查来源）、`open`、`run`、`finish`。
- `engine_session::lobby::Lobby`：`login`、`select`（登录和选角）。
- `engine_session::SessionHandler`：`on_frame`、`on_event`、`on_map_event`、`on_timer`、
  `timers`、`on_takeover`、`on_idle`、`on_heartbeat`。
- 命令表：`commands::Registry::register(名字, 阶段, 领域, 处理函数)`。
- 存档：`write_behind::Batch` 和 `sqlite::Schema`。
- 客户端：每个命令标一个 `CommandPhase`。

### 6.2 要换掉

- 协议 schema（`schema/`），`server/crates/shared` 的模型和编解码；
- `XlqyEndpoint`、`XlqyLobby`、`XlqySession`、`commands.rs`；
- `World` 和所有玩法模块；
- 存档格式；
- `data/` 和编译器；
- 全部客户端 crate。

### 6.3 客户端：做法可以借鉴，代码要重写

客户端 crate 全是 XLQY 专用。值得照搬的做法：

- 状态放普通结构，每帧按 key 投影成精灵（`WorldVisualRegistry`）；
- 固定的帧阶段顺序（Movement → ActorAction → Projection），加有测试锁住的调度快照；
- `select_frame` 动作计时；本地英雄用状态机，远端用"状态码 → 动作"表；
- `xlqy://` 资源读取器（限时解码、图集缓存）、裁剪到可见框、按字节 LRU；
- 网络回调写收件箱，Bevy 每帧取；
- 不碰 IO 的逻辑 crate（`core` 的 `UiModel` + `reduce`、`movement`），可以单独测。

XLQY 专用、换游戏要改的：原版深度排序规则、800×600 画面、40 ms 节拍、中文动作名和
状态码表、纸娃娃合成规则和 `extra` 外观字符串、地图资源格式、技能特效状态机和移动码、
伤害数字美术。

### 6.4 还没拆干净的地方

做第二个游戏前，最好先处理这些：

1. 没有 `Game` trait 或 `run_server::<G>()` 这种一键入口，每个游戏要手写约 500 行
   接线（参考 `ws.rs` 的 `game_loop`）。
2. 全服一个 World 一把锁；按地图拆所有者（阶段 3b）推迟了。
3. 玩家状态在会话缓存和 `World.online` 里各有一份。
4. 地图事件分发（`deliver_map_events`）和 8 条邮箱是游戏代码，通道没有上限。
5. 视野过滤是 XLQY 自己写的，realmkit 的 `engine-space` 没用上。
6. 玩家计时器（普攻、技能、buff）还在会话里，没移进世界所有者。
7. 离线托管角色的循环（`run_managed_character`）没走 `drive`。
8. 存档信封和迁移在游戏代码里。
9. 通行判断、移动校验、碰撞在游戏代码里。
10. 没有通用内容 crate，也没有测试工具包。
11. realmkit 没有客户端连接驱动和快照应用。XLQY 客户端只用了 `engine-client` 的
    `CommandPhase` 和 `Backoff`，发送闸门和重连状态机是自己写的。
12. `LOGIN_VERSION` 两边各一份，协议绑定生成两次。

## 7. 文档和代码对不上的地方

写这篇时发现的：

- `docs/movement-protocol-v2.md`：描述的 `C2sMoveCommand` 只有编码函数和测试，
  线上客户端发的仍是 `C2sRun` / `C2sMove` / `C2sStand`。
- `docs/architecture/server.md`：只列了 4 个引擎 crate，还引用了已经不存在的
  `src/web_origin/` 和 `simulation_clock` 模块（来源检查现在是
  `engine_net::origin::Policy`）。
- `docs/design/engine-framework.md`：任务表把 3a 标成完成，但进展记录里
  "玩家计时器移进所有者"仍是下一步。
- `docs/skill-system-taxonomy.md`：类型化技能计划已经加载，战斗代码还没用。

## 8. 速查

| 想看或想改 | 去哪里 |
|---|---|
| 协议消息 | `schema/protocol/*.fbs`；服务端 `server/crates/shared/src/encode.rs`；客户端 `client/crates/wire/src/decode.rs` |
| 服务端收包和分发 | `server/crates/server/src/ws/session_handler.rs` → `session.rs` 的 `handle_msg_inner` |
| 世界状态、tick、广播、视野 | `server/crates/server/src/world.rs`、`world/client_view.rs`、`world/mailboxes.rs` |
| 技能校验、释放、飞行 | `session.rs`（UseSkill 分支、`release_source_skill`、`apply_source_skill_impact`）、`skills.rs` |
| 伤害、死亡、经验、掉落 | `server/crates/server/src/combat.rs`、`server/crates/shared/src/formulas.rs` |
| buff | `server/crates/server/src/effects.rs` |
| 登录、顶号 | `ws.rs` 的 `XlqyLobby`、`session.rs` 的 `login_step`、`session/takeover/` |
| 存档 | `server/crates/server/src/db/` |
| 客户端帧顺序 | `client/src/main.rs` 的 `register_client_systems`、`client/src/game_render/frame_schedule/schedule_snapshot.txt` |
| 客户端收包 | `client/src/platform/web/mod.rs`（网页）、`client/src/platform/native/`（桌面原生） |
| 状态投影成画面 | `client/src/game_render/world_sync/mod.rs`、`client/src/game_render/mod.rs` 的 `WorldVisualRegistry` |
| 角色和动作 | `client/src/game_render/actors/`、`client/crates/core/src/animation.rs` |
| 技能特效 | `client/src/game_render/vfx/`、`client/crates/core/src/skill_presentation/` |
| 本地移动 | `client/crates/movement/`、`client/src/movement_sync/` |
| 界面 | `client/src/screen_ui/`、`client/crates/core`（`UiModel` + `reduce`） |
