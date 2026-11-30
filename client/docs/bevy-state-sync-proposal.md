# XLQY Bevy 前端状态同步 Proposal

状态：状态同步设计继续有效；渲染边界于 2026-08-23 更新。

结论：现有 Bevy/Rust WASM 前端继续可用；真正要修的是状态同步边界。我们不使用
Lightyear，也不把 JS Canvas renderer 扩展成正式方案。Bevy 负责 app loop、资源加载和
world-space 渲染，egui 负责 screen-space UI；移动/状态一致性继续使用自有 FlatBuffers
协议和 presentation 分层解决。

## 背景

之前的问题不是“Bevy 本身太重到不可用”。Lightyear spike 变重，是因为它拉入了 Lightyear example stack、debug/gui tooling、Bevy renderer、egui inspector 等一整套额外依赖；而且它只是 movement grid，没有真实地图/建筑。

现有 `client/` 里的 Bevy 前端已经有真实 XLQY 逻辑：

- fbs `/ws` binary wire。
- `xlqy-wire` 解码 FlatBuffers。
- `xlqy-core` typed `WorldSnapshot` / `ViewState`。
- map descriptor + scene JSON + tile grid。
- source painter order 遮挡排序。
- player-centered minimap crop。
- `Walker` 做本地 smooth walking。

所以我们应该回到 Bevy，但把“server push 覆盖前端 presentation”的问题正式建模。

## 核心问题

现在 server 会持续推 `S2cWorldSnapshot` 或 typed events。危险点是：

```
server snapshot char.x/y
        │
        ▼
authoritative WorldSnapshot
        │
        ▼
renderer/player camera 直接读取
        │
        ▼
覆盖本地 walking/presentation
```

如果 renderer 或 `apply_s2c_to_world` 把 owning player 的位置每 tick 直接写进正在走路的本地状态，就会出现：

- 走几步被拉回旧位置。
- server 的慢一拍快照覆盖 client 预测。
- 以后不只是 position，窗口状态、技能施法 presentation、拖拽物品、对话选择等也可能被 tick snapshot 清掉。

这不是 Lightyear 能不能解决的问题；这是 distributed state ownership 的边界问题。

## 设计原则

### 0. 默认不 tick 全量覆盖；tick 只做最小心跳/摘要

新的默认策略：

- 不再依赖 server 每 tick 推全量 `WorldSnapshot` 来驱动客户端画面。
- 如果保留 tick，它只能是最小状态：
  - heartbeat / sequence / session revision
  - server time
  - local player minimal observed summary（可选）
  - remote entity movement summary（可选）
  - dirty flags / revision counters
- 大部分 gameplay state 通过 server-sent typed events 同步：
  - inventory changed
  - stats changed
  - skill cooldown changed
  - task changed
  - dialogue changed
  - trade/social changed
  - enter map / teleport / revive
- 客户端 presentation 不接受 tick 覆盖。

理由：绝大多数时候 client state 与 server state 是一致的；持续全量 snapshot 的收益低，但覆盖本地 presentation 的风险很高。

### 1. 分清 authoritative state 和 presentation state

`WorldSnapshot` 是 server authoritative gameplay state，不等于画面上每帧直接使用的 presentation。

新增/正式化：

```
WorldSnapshot              # server authoritative，来自 fbs
PresentationState          # client local/predicted/transient
ViewState                  # UI typed view，由 WorldSnapshot + UiModel 构建
RenderFrame                # renderer 使用的最终帧输入
```

Owning player 的屏幕位置必须来自 `PresentationState.player_pos` / `Walker.pos`，不是直接来自 `WorldSnapshot.char.x/y`。

### 2. server snapshot 只能 seed/resync owning player，不能每 tick drive 它

对本地玩家：

允许 snapshot 改 `Walker.pos` 的情况：

- 第一次进入世界。
- 地图切换。
- teleport / travel / death-revive / 挂机大跳。
- server 明确 `Correction` / `Rejected` / `Resync`。
- 偏差超过 hard threshold，例如 500px。

不允许 snapshot 改 `Walker.pos` 的情况：

- 正常走路中。
- 小幅位置差。
- server 只是 heartbeat/full snapshot observation。

现有代码里已经有正确雏形：

```rust
let map_changed = map != walker.last_map;
let jumped = server.distance(walker.pos) > 500.0;
if !walker.have_pos || map_changed || jumped {
    walker.pos = server;
}
```

这个规则应该变成正式 invariant，并写测试。

### 3. movement ack/correction 是独立通道

不要让 `S2cWorldSnapshot.char.x/y` 承担 movement ack 的职责。

推荐 movement wire 先采用 relaxed/client-submit 模式：

- `C2sMoveCommand`
  - `seq`
  - `map_id`
  - client current position
  - target / path checkpoint（可选）
  - client movement state copy（position, facing, moving, speed）
  - `client_time_ms`
- `S2cMoveAck`
  - `seq`
  - `kind`: `Ack | Stale | Correction | Resync | Rejected`
  - `position`
  - `map_id`
- `S2cEntityMovement`
  - for other players/NPCs

当前 `xlqy-wire` 已有 `MoveAckKind`、`MoveAck`、`EntityMovement` 类型，方向是对的。

规则：

- client 先移动并渲染，不等 server。
- client 按 checkpoint/节流上报自己的当前 copy 到 server。
- server 做轻量 verification：
  - map_id 是否一致
  - position 是否在 passable cell
  - 距离上一 accepted position 是否超过 relaxed speed/leash
  - 是否跨地图/teleport 未授权
- 当前开发阶段 verification 放松：只拒绝明显非法或地图不一致；不做严格 walk-time 校验。
- `Ack`：server 接受 client position，推进 `Walker.last_server`，不直接 snap `Walker.pos`。
- `Correction`：平滑拉回或按阈值 snap。
- `Rejected`：停止本地 run，回到 server position。
- `Resync`：清空 local path，重建 state。
- `Stale`：忽略。

### 4. 每 tick full snapshot 要变成 observation，不是 command

`WorldSnapshot` 不应该每 tick 来。如果短期保留 full snapshot，它只是 observation：

- 更新生命/法力/装备/背包/技能/cooldown/任务等 authoritative fields。
- 更新地图 ID、静态状态、其它实体。
- 对本地玩家 position 只更新 `ObservedPlayerState.last_seen_server_pos`，不驱动 `Walker.pos`。

更明确一点：

```
world.char.x/y              # server observed position
walker.pos                  # local presentation position
walker.last_server          # last accepted/corrected checkpoint
renderer.player_pos         # uses walker.pos
debug.prediction_gap        # distance(walker.pos, walker.last_server)
```

### 5. 字段按 ownership 分类

必须把前端字段分类，避免未来 UI/presentation 被 snapshot 清掉。

| 类别 | 例子 | 谁拥有 | server push 行为 |
|---|---|---|---|
| authoritative durable | bag/equip/gold/quest/skill levels/stats | server | 直接 apply |
| authoritative observed | local char x/y during normal walking | server observes | 更新 observed，不覆盖 presentation |
| correction command | move rejected/correction/map change/teleport | server | 显式修改 presentation |
| client presentation | walker.pos/target/animation/floating text/local drag item | client | server 不直接覆盖 |
| UI interaction state | open windows/z order/selected tab/selected quest row/carried item | client | server data refresh 不重置 interaction |
| remote presentation | other players/NPC movement interpolation | server data + client interpolation | 插值，不 snap every frame |
| static resources | map descriptor/scene objects/catalogue/assets | server/resource host | load/cache，不参与 tick overwrite |

## Bevy 架构建议

保留现有 Bevy frontend，但拆薄边界：

```
client/
  crates/core       # typed state/view/reduce, pure
  crates/wire       # fbs decode/apply/encode
  src/main.rs       # Bevy app + renderer + browser IO
```

下一步可以再拆：

```
crates/presentation # Walker, movement prediction, reconciliation policy
crates/render-bevy  # map/sprite/HUD rendering systems
```

但第一步不需要大拆目录，先把 invariant 固化。

## 系统分层

### Network ingest

职责：

- decode fbs。
- apply authoritative fields 到 `WorldSnapshot`。
- movement event 写入 `MoveInbox`。
- 不直接改 Bevy render entities / camera / `Walker.pos`，除非明确 correction event。

### Presentation/reconciliation

职责：

- 消费 `MoveInbox`。
- 维护 `Walker`。
- 判断 snapshot seed/resync/correction。
- 输出本地 player render position。

### Render

职责：

- world plane 使用 `walker.pos` 作为 camera/local player。
- remote entities 使用 `WorldSnapshot.entities + interpolation cache`。
- UI windows 使用 `ViewState + UiModel`。

禁止：

- renderer 直接把 `WorldSnapshot.char.x/y` 当本地玩家实时位置。

## 当前代码应保留的点

已有正确方向：

- `Walker.pos` 是 local authoritative/presentation position。
- `FBS_WORLD.char` 只在初次、地图变化、大跳时 seed/resync。
- `MoveResult accepted=true` 不覆盖 `WorldSnapshot.char.x/y`，已有测试：
  - `typed_events_apply_to_existing_world_without_ack_position_overwrite`
- `MOVE_LEASH` 防止 client 跑太远后被大幅拉回。
- `source_painter_order` 和 minimap 比例逻辑应该保留。

这些不是临时 hack，应升级成正式设计。

## 需要修/补的点

### P0：停掉 full tick 或压缩成最小 tick

先改 server/client wire 语义：

- server 不再周期性推完整 `S2cWorldSnapshot`。
- 登录/进图/重连/显式 resync 时发送完整 snapshot。
- 普通运行时只发 typed events。
- 若需要 liveness，发送 `S2cHeartbeat`。
- 若需要 debug/reconciliation，发送最小 movement ack/correction，不发可覆盖本地 presentation 的完整 char position。

### P1：写 invariant tests

测试至少覆盖：

1. full `S2cWorldSnapshot` 到来时，normal walking 中不覆盖 `Walker.pos`。
2. map change 覆盖 `Walker.pos` 并清空 local path。
3. large jump 覆盖 `Walker.pos`。
4. `MoveAck::Ack` 只更新 `last_server`，不 snap。
5. `MoveAck::Correction/Rejected` 才修改 presentation。
6. UI `z_order/open_window/selected` 不因 world snapshot 刷新而重置。

### P2：把规则集中成函数

不要让 sync 规则散在 `ws_drain`。

建议：

```rust
enum LocalPlayerSyncDecision {
    IgnoreObservation,
    SeedInitial,
    MapChanged,
    LargeJump,
    Correction,
    Rejected,
}

fn reconcile_local_player(
    walker: &mut Walker,
    observed: ObservedChar,
    event: PlayerSyncEvent,
) -> LocalPlayerSyncDecision
```

这样以后 renderer 换不换、Bevy 拆不拆，都不会破坏规则。

### P3：WorldSnapshot apply 不能全量覆盖 volatile fields

`apply_s2c_to_world(World(snapshot))` 当前会 `*world = snapshot.clone()`，只保留 catalogue。这个对 durable authoritative fields 可以，但要小心：

- 不应该让 local interaction state 存在 `WorldSnapshot` 里。
- 如果 `WorldSnapshot.char.x/y` 是 observation，则 renderer 不能直接读它。
- 对 partial snapshot，要避免 absent fields 清空已有状态。

短期仅在 initial/resync 接受 Path A full snapshot；正常运行不要用 full snapshot 作为 tick。

### P4：remote entity interpolation

其它玩家/NPC可以走 interpolation cache：

```
RemoteEntityPresentation {
  last: position/time,
  next: position/time,
}
```

server updates 可以驱动 remote presentation，但也不要每 tick snap。

## 为什么不用 Lightyear

Lightyear 解决的是通用 networking/prediction framework，但引入它会带来：

- Bevy/Lightyear runtime 复杂度。
- schema/protocol 需要迁移到它的组件模型。
- frontend wasm 体积和启动时间不可控。
- 我们已有 source protocol/flatbuffers/movement semantics。

我们需要的是“状态 ownership 规则”，不是一个新 networking engine。

## 为什么可以继续用 Bevy

Bevy 的问题主要是依赖体积和 feature 控制，不是状态同步模型本身。

回到 Bevy的条件：

- 不拉 Lightyear。
- 不拉 inspector/debug UI 进生产。
- feature set 收敛。
- gzip/br serving。
- 业务状态同步按本 proposal 分层。

Bevy 可以继续承担：

- app loop
- wasm canvas
- texture/image loading
- sprite/map/HUD rendering
- input handling

状态一致性由我们自己的 `core/wire/presentation` 管。

## 推荐执行

1. 接受本 proposal：Bevy frontend，no Lightyear。
2. 停掉 server full snapshot tick；只保留 initial/resync full snapshot。
3. client movement 先采用 relaxed client-submit：client 上报自己的 position copy，server 轻量 verification。
4. 把 local player sync invariant 抽出来并测试。
5. 跑现有 movement repro，确认 server snapshot 不再把人拉回旧位置。
6. 再处理 Bevy wasm 体积：release/gzip/feature trimming。

优先级：先 correctness，再 size。
