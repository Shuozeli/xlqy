# State consistency and sync design

Status: design + staged implementation note.

Implementation status:

- 2026-08-15: schema migration started. `S2cWorldSnapshot` now has `kind` and `session_revision`; `S2cHeartbeat` exists as the periodic liveness/time frame.
- 2026-08-15: server login still sends one initial `S2cWorldSnapshot`; the effect tick no longer sends a full snapshot and sends `S2cHeartbeat` instead.
- 2026-08-15: `S2cMoveResult` keeps legacy `accepted` and adds `kind: Ack | Correction` for staged migration.
- 2026-08-15: WASM client applies typed events into `WorldSnapshot` for state/attrs, inventory/gold, skills, NPC visibility/change/despawn/update/death, remote player run/stand, and movement correction. Accepted movement acks do not overwrite local player position.
- 2026-08-15: WASM client applies dialogue/task/social/trade typed events into `WorldSnapshot`: dialogue node open/close, task lifecycle/objective projection, team roster plus inspection profile, friend list, and direct trade state.

## Context

The current Bevy/WASM FlatBuffers path uses `S2cWorldSnapshot` as a full dynamic client state pushed every effect tick, roughly once per second. That was useful for the first JSON-to-FBS cutover because the client could replace its local `WorldSnapshot` wholesale.

That model is now causing distributed state consistency problems. The clearest example is player movement: the client predicts and renders local walking immediately, but the periodic snapshot also carries `char.x/y`; when that snapshot is stale, the client can overwrite its own predicted position and rubber-band.

The same failure mode can happen outside movement:

- local item drag or pending inventory interaction can be reset by an older bag snapshot;
- cast/attack animation state can be overwritten by a coarse state frame;
- selected NPC, hover state, window input, dialogue choice state, or pending UI action can be lost;
- a server snapshot serialized before a command response can arrive after the response and regress part of the client state.

The original C++ client/server protocol does not use a per-second full world replacement. It has a one-second server timer, but that timer resets counters and advances gameplay timers. Client state is synchronized through specific messages: movement packets, state/effect updates, inventory updates, NPC events, map events, and explicit correction packets.

## Design goal

Move from "periodic full-state replacement" to "initial/resync snapshots plus typed event stream".

The protocol should make ownership explicit:

- which side owns a state field;
- whether the client may predict it;
- whether the server may overwrite it;
- whether updates are steady-state events, explicit corrections, or resync snapshots;
- what ordering/revision rule prevents stale data from replacing newer local state.

## State classes

### 1. Server authoritative durable state

The server owns the outcome. The client may render optimistic UI, but the durable result must come from server messages.

Examples:

- HP, mana, thew, dander, death and revive state;
- level, exp, numen, fame, honor, rank, PK mode;
- base/fight/live points and allocated attributes;
- bag, equipment, gold, store gold, item gold;
- skills, learned levels, cooldown counters;
- quest/task records and task variables;
- team, friend, guild, marriage, trade, vending state;
- map id after teleport, portal use, recall, random transmit;
- authoritative status effects and long-lived buffs/debuffs.

Sync model:

- Send as server events when changed.
- Initial login/reconnect snapshot may include them.
- Periodic full replacement is not the normal path.
- If a field has fast countdown behavior, prefer server start/end timestamps or explicit timer events over replacing the whole domain each second.

### 2. Client-predicted transient state

The client owns presentation until the server sends an explicit correction or authoritative transition.

Examples:

- local player walking position while following a path;
- local path, current waypoint, facing, run/stand animation;
- short-lived action animation, cast wind-up presentation, hit floaters;
- local selection, hover, held/dragged item, focused input text;
- pending click-to-interact route and queued local interaction;
- open windows, active tabs, scroll position, modal draft input.

Sync model:

- Do not include these in periodic snapshots.
- Do not overwrite them from ordinary state updates.
- Server can correct only with an explicit correction event, for example movement rollback.
- Server can reset them only through an authoritative transition, for example map enter, death, teleport, disconnect, or dialogue close.

### 3. Observed world state

The client observes this state; it does not own the truth, but it may interpolate or animate between server events.

Examples:

- nearby players and their run/stand/sit/action presentation;
- NPC spawn/despawn, HP, death, state/effects, AI movement;
- floor item spawn/despawn;
- map PK mode, weather, screen fade, map-wide presentations;
- active projectiles, skill geometry, delayed impact effects.

Sync model:

- Prefer server-sent events.
- Interpolate presentation locally.
- Low-frequency resync is acceptable, but it must target observed entities only.
- It must not overwrite the local player's predicted movement or UI transient state.

### 4. Static reference data

Definitions are immutable during a session unless the server announces a catalogue revision.

Examples:

- item definitions and icon ids;
- skill definitions;
- sprite descriptors and asset ids;
- map descriptors, tile manifests, minimap assets;
- UI texture/layout manifests.

Sync model:

- Send once at login or fetch by id/hash.
- Cache by content id or catalogue revision.
- Never push every second.

## Snapshot policy

Snapshots are still useful, but they should be scoped.

### Initial snapshot

Sent after login/select-char or map enter. Establishes baseline state:

- character durable state;
- current map id and initial spawn position;
- initial nearby visible entities and floor items;
- inventory/equipment/skills/task state needed to render first frame;
- active dialogue/trade/task panel if reconnecting into one.

This snapshot may set local player position because no local prediction exists yet.

### Explicit resync snapshot

Sent only when requested or when the server detects client state drift. It must include:

- reason;
- domain mask or affected domains;
- revision/sequence;
- whether local predicted movement/UI transient state must be cleared.

Default behavior should be domain-merge, not whole-client replacement.

### Periodic heartbeat

Heartbeat is allowed, but it should not carry state that mutates gameplay/UI domains.

Suggested shape:

- connection id/session revision;
- server time;
- maybe ping/heartbeat sequence;
- optional domain revision counters.

It must not carry `char.x/y`, inventory, UI state, or other fields that can overwrite local interaction.

## Movement model

Use the original protocol semantics:

- `Run`: client begins local movement immediately; server validates state/speed, enters run state, records run start, broadcasts to observers.
- `Pos` / current `Move`: client sends reached checkpoint coordinates; server validates and updates authoritative position.
- `Stand`: client ends local movement; server enters stand state and broadcasts direction/presentation. Server should not adopt `Stand.x/y` as the source of position truth.
- `PosCorrection`: server sends only when it rejects a checkpoint or rolls back. Client must snap to this correction and clear local route.

Rules:

- The local player renderer reads `walker.pos`, not periodic `Snapshot.char.x/y`, during normal movement.
- Accepted checkpoints advance a server confirmation cursor/leash only.
- Rejected checkpoints or explicit correction events are the only normal movement rollback path.
- Map enter, teleport, recall, death/respawn, and reconnect are authoritative transitions that may reset `walker.pos`.

Schema direction:

- Rename or document `C2sMove` as source `Pos` / `PositionCheckpoint`.
- Keep wire ids stable until a migration window is planned.
- Split `S2cMoveResult` into either:
  - `S2cPosAck` and `S2cPosCorrection`, or
  - one table with `kind: Ack | Correction`, where only `Correction` mutates local predicted position.
- Remove local-player position from steady-state `S2cWorldSnapshot`, or keep it only in initial/resync snapshots with a clear snapshot kind.

## Field classification table

This section classifies the current FlatBuffers snapshot fields. The key rule is: `S2cWorldSnapshot` is allowed as a baseline/resync envelope, but it should not be the normal per-second state transport.

### `S2cWorldSnapshot` top-level fields

| Field | Owner / state class | Normal sync mode | Periodic push? | Can overwrite local state? | Notes / target protocol |
| --- | --- | --- | --- | --- | --- |
| `char` | Mixed: durable character data + movement + presentation | Split by domain | No full `char` tick | Only initial/resync, and only selected subdomains | `char.x/y` is the dangerous part. Decompose into identity/progression/attributes/vitals/economy/placement. |
| `entities` | Observed world state | Enter/leave/update events, plus explicit AOI resync | No full tick | Yes for observed entities; no for local player predicted position | Local player's renderer should not be driven by periodic entity/character position. |
| `bag` | Server-authoritative durable inventory | Inventory mutation events + inventory resync | No | Yes, with inventory revision | Drag/drop local UI state stays outside the inventory domain. |
| `equip` | Server-authoritative durable equipment | Equip/unequip result events + equipment resync | No | Yes, with equipment revision | Derived stats/sprite changes should be ordered with the equipment transaction. |
| `skills` | Durable skill list + runtime cooldown timers | Skill learned/upgraded events; cooldown start/end events | No full list tick | Skill list yes by revision; cooldowns should be timestamp-based | Prefer cooldown expiry timestamps over sending decreasing numbers. |
| `quests` | Server-authoritative durable quest state | Quest accept/update/complete events + quest resync | No | Yes, with quest revision | UI selection/expanded state is client-local. |
| `task_query` | Request/response panel data | Response to query/open-panel only | No | Yes for that query result, not global task state | Treat as panel data, not global world state. |
| `nearby` | Observed/social convenience view | Open-panel response or visibility/social events | Usually no | Yes for panel list; no for movement/presence core | Refresh only while the panel is open if needed. |
| `team` | Server-authoritative social/session state | Team events: join/leave/leader/loot/member vitals | No full team tick | Yes by team revision | Member HP can be a scoped small update while team UI is active. |
| `friends` | Server-authoritative social list + presence | Login/open-list snapshot, friend/presence events | No full tick | Yes by social revision | Presence should be event-driven. |
| `enemies` | Server-authoritative social list | List mutation events + explicit list fetch | No | Yes by social revision | Same treatment as friends/blocked. |
| `blocked` | Server-authoritative social list | List mutation events + explicit list fetch | No | Yes by social revision | Same treatment as friends/enemies. |
| `trade` | Server-authoritative active trade session | Trade session events after every mutation | No | Yes by trade revision | Lock/confirm/item/gold changes must be transactionally ordered. |
| `userdata` | Requested profile/user-card data | Response to inspect/profile request | No | Only the requested panel/model | Not part of global world state. |
| `portals` | Mostly static map data | Map enter/static map data load | No | Yes on map load/resync | Belongs with map metadata, not per-second world snapshot. |
| `combat` | Mixed: selected combat presentation + observed target state | Combat/action events; target/vitals updates | No full tick | Observed HP yes; selected target no | Client target selection is local transient. Server sends combat results, not periodic target reset. |
| `convo` | Server-owned dialogue session + client UI transient | Dialogue node event / response to talk/action | No | Yes for active dialogue node; no for local input/hover | Dialogue open/close should be explicit events. |
| `autoplay` | Session/runtime setting | Toggle result + explicit config sync | No | Yes by settings/session revision | If local optimistic toggle exists, reconcile by revision/result. |

### `SnapChar` fields

`SnapChar` currently mixes several domains. Keeping it as one periodically pushed struct will keep causing unrelated local state to be overwritten.

| Field group | Fields | Owner / class | Normal sync mode | Periodic push? | Notes |
| --- | --- | --- | --- | --- | --- |
| Identity/profile | `name`, `prof`, `title`, `portrait`, `gender` | Durable character profile | Initial snapshot; profile/title change events | No | Rarely changes. Safe to overwrite only in profile/character revision. |
| Social/relationship labels | `partner`, `favor`, `master`, `prentice` | Durable social/relationship state | Relationship events or social resync | No | Should not ride along with movement/heartbeat. |
| Progression | `level`, `exp`, `numen`, `fame`, `honor`, `rank`, `rota` | Server-authoritative durable progression | Gain/spend/rank events + progression resync | No | Multiple values from one action should share one transaction/revision. |
| Base stats / allocation | `strength`, `celerity`, `body`, `soul`, `base_pts` | Server-authoritative durable stats | Stat allocation result + attribute resync | No | Client can preview allocation locally; commit result is server event. |
| Combat derived attributes | `accuracy`, `dodge`, `phys_atk`, `phys_def`, `magic_atk`, `magic_def`, `fire_atk`, `fire_def`, `thunder_atk`, `thunder_def`, `ice_atk`, `ice_def`, `poison_atk`, `poison_def`, `fight_pts` | Derived authoritative attributes | Attribute update when equipment/buff/stat changes | No full char tick | Bundle as `AttrUpdate` or equivalent. |
| Vitals/resources | `life`, `life_max`, `thew`, `thew_max`, `mana`, `mana_max` | Authoritative runtime resources | Vitals update on damage/heal/regen; optional scoped vitals tick | Maybe, scoped only | Do not send as full `char`. Prefer server timestamp + regen model when possible. |
| Economy | `gold` | Authoritative durable currency | `GoldUpdate` / inventory transaction event | No | Must be transactionally ordered with buy/sell/trade. |
| Life/capability state | `dead`, `speed` | Authoritative runtime capability | Death/revive/speed-effect/mount events | No full char tick | `speed` is input to client prediction, not a reason to rewrite position. |
| Placement | `map`, `x`, `y` | Mixed: map authoritative; local position predicted with server correction | `EnterMap`/teleport/resync/correction; checkpoint acks | No | Local-player `x/y` must not be periodically pushed. Use correction only when rejected/out-of-bounds. |
| Presentation assets | `mount`, `sprite`, `mount_sprite` | Authoritative presentation identity | Equipment/mount/state change events + initial map load | No | Prefer asset id/reference; avoid repeating large sprite payloads. |
| Life/production points | `live_pts` | Durable character resource | Resource gain/spend event | No | Same treatment as currency/progression. |

### `SnapEntity` fields

`SnapEntity` should represent observed entities in the current area of interest. It should not be the mechanism for correcting the local player's predicted movement every second.

| Field group | Fields | Owner / class | Normal sync mode | Periodic push? | Notes |
| --- | --- | --- | --- | --- | --- |
| Identity | `id`, `name`, `kind`, `profession`, `school`, `page`, `level`, `chr_file` | Entity identity/static presentation | Spawn/enter-AOI event; explicit AOI resync | No | Rare changes can be `EntityChanged`. |
| Position/motion | `x`, `y`, `direction`, `state` | Observed runtime presentation | `Run`, `Stand`, teleport, spawn, correction for observed entity | No full entity tick | For remote players/NPCs, interpolate from events. For local player, ignore periodic position. |
| Vitals | `hp`, `hp_max` | Authoritative runtime resource | Damage/heal/regen/vitals update | Maybe scoped | Can be batched for visible combat entities, not sent as whole-world snapshot. |
| Sprite definition | `sprite` | Static/presentation asset metadata | Catalogue/map-load/spawn asset reference | No | Prefer asset id/reference; avoid repeating large sprite payloads. |

### Item, skill, quest, social, and session structs

| Struct / field family | Current fields | Classification | Target sync |
| --- | --- | --- | --- |
| `SnapItem` in `bag`/`equip`/`trade` | `i`, `name`, `icon`, `qty`, `enchant`, `wear`, `wear_max`, `bound`, `quality`, `equippable`, `equip_slot`, `usable` | Durable inventory/session item instance plus display cache | Inventory/equipment/trade mutation events by domain revision. Static display fields should preferably reference `SnapItemDef`. |
| `SnapItemDef`, `SnapItemReq`, `SnapItemStats` | item catalogue/static requirements/stats | Static reference data | `S2cCatalogue` on version mismatch or map/login preload. No periodic push. |
| `SnapSkillEntry` | `skill_id`, `name`, `level`, `cooldown` | Durable skill level + runtime cooldown | Skill list event for level changes; cooldown event with server expiry time. Avoid ticking full skill list. |
| `SnapSkillDef`, `SnapSkillLevel` | skill catalogue/static level data | Static reference data | `S2cCatalogue` by content version. |
| `SnapQuest`, `SnapQuestObj` | quest durable state/progress | Server-authoritative durable quest domain | Quest events and quest resync by revision. |
| `SnapQueryRow` | query/table/panel row data | Request-scoped panel result | Response to query only. Do not attach to world snapshot ticks. |
| `SnapCombat` | `name`, `hp` | Observed combat presentation | Combat target/vitals event. Client-owned selected target should not be overwritten. |
| `SnapPortal` | map transition metadata | Static/observed map data | Map load/enter-map data; resync only on map change. |
| `SnapConvo` | `speaker`, `text`, `options` | Server-owned dialogue node | Dialogue events: open/node/update/close. |
| `SnapNearby` | `name`, `level`, `prof` | Panel/list projection | Open-panel response or incremental presence events. |
| `SnapTeam`, `SnapTeamMember` | team membership/settings/member vitals | Session/social domain | Team events by revision; optional scoped vitals update for visible UI. |
| `SnapFriend` | social relation + presence | Social domain | Friend list fetch plus relation/presence events. |
| `SnapTrade`, `SnapTradeSide` | active trade transaction | Server-authoritative session domain | Trade events after each mutation. Must use revision/transaction id. |
| `SnapUserData` | inspected user profile | Request-scoped profile/card data | Response to inspect/profile request only. |
| `S2cCatalogue` | `item_defs`, `skill_defs` | Static reference data | Versioned catalogue load. Client cache until version changes. |

### Immediate classification decisions

1. `S2cWorldSnapshot` should be renamed conceptually to `S2cInitialWorldSnapshot` / `S2cResyncSnapshot`, or carry an explicit `snapshot_kind`.
2. No top-level field in `S2cWorldSnapshot` should be sent every second as a blind replacement.
3. The local player's `char.x/y` is only valid in:
   - initial map entry,
   - teleport/map transition,
   - explicit resync,
   - explicit movement correction.
4. Client-local transient state must be outside server replacement domains:
   - current path interpolation,
   - selected target,
   - hover/focus/input draft,
   - inventory drag/drop ghost,
   - panel scroll/expanded state.
5. Each authoritative replacement domain needs a revision:
   - `character_profile_rev`,
   - `attributes_rev`,
   - `vitals_rev`,
   - `inventory_rev`,
   - `equipment_rev`,
   - `quest_rev`,
   - `team_rev`,
   - `social_rev`,
   - `trade_rev`,
   - `map_rev` / `aoi_rev`.

## Periodic push candidates

These are acceptable periodic or timer-driven pushes if they are scoped and cannot regress client interaction state.

| Domain | Periodic? | Preferred sync |
| --- | --- | --- |
| Heartbeat / liveness | Yes | Lightweight heartbeat, no gameplay fields |
| Server time | Yes | Heartbeat or time sync event |
| Cooldown display | Maybe | Start/end timestamps or cooldown event; avoid full skill list each second |
| Buff/debuff countdown display | Maybe | Effect add/remove plus server expiry time; periodic only for correction |
| HP/MP/thew/dander regen | Maybe | Event on value change, or batched small `VitalsUpdate`; no full snapshot |
| Online time / anti-addiction timer | Maybe | Dedicated timer command/event |
| NPC AI ticks | No direct client full sync | NPC run/stand/pos/state events; occasional observed-entity resync |
| Floor items | No | Spawn/despawn/update events |
| Inventory/equipment | No | Inventory event after mutation |
| Local player position | No | Run/Pos/Stand plus explicit correction |
| Nearby players | No full snapshot | Player run/stand/sit/action events; scoped visibility enter/leave |
| Dialogue/task UI | No | DialogueNode/TaskSnapshot/TaskPanel events |
| Trade/vending/team/friend | No | Domain-specific events |
| Static catalogues/assets | No | Login catalogue or fetch-by-id |

## Server-sent event candidates

These should be event-driven:

- `EnterMap`, `LeaveMap`, `MapPkMode`;
- `Run`, `PosCorrection`, `Stand`, `Sit`, `Jump` if implemented;
- `StateUpdate` for durable combat/vitals changes;
- `AttrUpdate` for attributes and derived stats;
- `Inventory`, `GoldUpdate`, `SkillList`;
- `NpcSpawned`, `NpcChanged`, `NpcDespawned`, `NpcDied`, `NpcUpdate`;
- `FloorItem`;
- `ActionResult`, `SkillPresentation`, `ScreenFade`, `MapPresentation`;
- `DialogueNode`, `Question*`, `TaskSnapshot`, `TaskPanel`;
- `TeamUpdate`, `FriendList`, `TradeState`, `Vending*`, `Guild*`.

## Revision and ordering rules

The protocol should avoid stale overwrite bugs by adding revision semantics where needed.

Recommended rules:

- Each domain has a monotonically increasing revision when server state mutates.
- Client applies a domain event only if its revision is newer than the last applied revision for that domain.
- Command responses should carry revisions for domains they mutate.
- Resync snapshots carry per-domain revisions.
- Local transient state is not part of domain revision replacement unless the event explicitly says to clear it.

Movement can use a separate sequence:

- client run sequence;
- checkpoint sequence;
- server correction references the run/checkpoint it rejected.

## Migration plan

### Phase 1: stop position overwrite

- Treat `S2cWorldSnapshot.char.x/y` as initial/resync-only for the local player.
- During normal movement, ignore snapshot position for `walker.pos`.
- Keep explicit movement correction path as the only rollback.

### Phase 2: classify snapshot fields

- Mark every `S2cWorldSnapshot` field as one of:
  - initial/resync only;
  - durable domain event candidate;
  - observed world event candidate;
  - static catalogue;
  - local transient, should not be in server snapshot.

### Phase 3: schema proposal

- Add `S2cHeartbeat`.
- Add snapshot kind: `Initial | Resync`, or replace `S2cWorldSnapshot` with `S2cInitialSnapshot` and `S2cResyncSnapshot`.
- Add/clarify `S2cPosAck` and `S2cPosCorrection`.
- Add domain revision fields to events that replace durable state.

### Phase 4: server changes

- Stop steady-state per-second `S2cWorldSnapshot`.
- Keep login/reconnect snapshot.
- Emit heartbeat each tick if the client still needs liveness.
- Emit scoped domain events from existing mutation points.

### Phase 5: client changes

- Maintain a typed client store by domain.
- Apply server events into that store.
- Keep local transient state outside server-owned store.
- Merge resync snapshots by domain, not by whole-client replacement.

## Open decisions

1. Should `S2cWorldSnapshot` be kept with a `kind`, or should we split it into `S2cInitialSnapshot` and `S2cResyncSnapshot`?
2. Should movement `C2sMove` be renamed to `C2sPos` now, or documented first while keeping generated names stable?
3. Which domains need revisions immediately: inventory, skills, tasks, trade, dialogue, movement?
4. Do we need an observed-entity resync interval for nearby NPC/player drift, or can visibility events plus action events cover it for now?
5. Should cooldowns and effect timers be pushed as countdown values, or as absolute server expiry times?
6. What is the minimum heartbeat payload needed by the WASM client?
