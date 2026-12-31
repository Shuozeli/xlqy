# Authoritative Server Architecture (`server/`)

The game server is a self-contained Rust workspace under [`server/`](../../server/) built on `tokio` and `axum`. Its game-agnostic engine lives in its own repository, [Shuozeli/realmkit](https://github.com/Shuozeli/realmkit), and is pinned here by git commit; see [Engine Framework Extraction](../design/engine-framework.md). `tools/check_engine_boundary.py` (run in CI) fails when an engine crate comes from anywhere else or from a different commit. It serves both online multi-player deployments and single-player local desktop sessions from the same `server` binary.

## Workspace Crates

| Crate | Path | Responsibility |
|---|---|---|
| `engine-clock` | realmkit `engine/clock` | Engine (game-agnostic): deterministic simulation clock and fixed-frame tick pacing. |
| `engine-net` | realmkit `engine/net` | Engine: WebSocket link liveness and write pacing, disconnect reasons, browser Origin allowlist, no-JSON serving contract. |
| `engine-persist` | realmkit `engine/persist` | Engine: one SQLite file with ordered migrations, Argon2 password hashing, resume tokens. |
| `engine-session` | realmkit `engine/session` | Engine: the event loop of one connected player (`drive` + `SessionHandler`): takeover, client frames, mailbox, map events, game timers, idle limit, heartbeat, in a fixed priority order; after 8 frames and events in a row, a due heartbeat or timer goes first. |
| `xlqy3-server` | `server/crates/server` | Main authoritative server binary (`src/main.rs`) and library (`src/lib.rs`). WebSocket transport, world simulation, persistence, gameplay systems, snapshot encoding. |
| `xlqy3-shared` | `server/crates/shared` | FlatBuffers-generated protocol bindings (`schema/protocol/*.fbs`), shared value types, map/catalogue binary decoders. |
| `xlqy3-test-world` | `server/crates/test-world` | Declarative JSON world fixtures, account/character validators, and deterministic scenario seeding for tests (never served in production). |
| `xlqy3-e2e` | `server/crates/e2e` | End-to-end protocol harness driving real server instances over binary WebSocket frames. |
| `map-compiler` | `server/tools/map-compiler` | Compiles map metadata and obstacle grids into typed binary/runtime inputs. |
| `catalogue-compiler` | `server/tools/catalogue-compiler` | Compiles item/equipment declarations into binary FlatBuffers catalogues (`data/items/catalogue.fbs`). |

## Component Architecture

```mermaid
flowchart TB
    subgraph Edge["Network & Snapshot Edge"]
        Origin["engine-net origin + serving<br/>(exact Origin allowlist, no-JSON guard)"]
        WS["ws/<br/>(binary FlatBuffers /ws)"]
        Snap["snapshot/<br/>(S2cWorldSnapshot & delta encoder)"]
    end

    subgraph Core["Session & Spatial Core"]
        Session["session/<br/>(per-player auth, command dispatch,<br/>pvp, jump, skill_release, assistant_*)"]
        World["world/ + movement + passability/<br/>(maps, AOI, obstacles/traps, portals,<br/>dungeon/Sky Tower instances)"]
    end

    subgraph Features["Gameplay Components"]
        Combat["Combat, Skills, Effects & PvP<br/>(combat, skills, effects, death, pvp)"]
        Quests["Quests & NPCs<br/>(task_ir, task_state, npc_task_marks)"]
        Economy["Items, Equipment & Economy<br/>(inventory, equipment*, loot, shop,<br/>crafting, gathering, trade, vending)"]
        Companions["Companions<br/>(pets, mounts, pet_mount, summons)"]
        Assistant["AI Assistant (仙侣助手)<br/>(assistant/* automation engine)"]
        AfkRewards["AFK, Welfare & Operations<br/>(afk, rewards, goals, operations)"]
        Social["Social & Logs<br/>(party, guild, social, chat, ranking, player_log)"]
    end

    subgraph Backing["Runtime Data & Persistence"]
        Clock["simulation_clock"]
        Data["data/ Typed Catalogues"]
        DB["db/ + SnapshotSink<br/>(one SQLite file, local and online)"]
    end

    Origin --> WS
    WS <--> Session
    Snap --> WS
    Session --> World
    Session --> Features
    World <--> Features
    World --> Snap
    Session --> Snap
    Assistant --> Combat
    Assistant --> Economy
    Assistant --> Quests
    Assistant --> Companions
    Features --> Data
    World --> Data
    Features --> Clock
    World --> Clock
    Features --> DB
    Session --> DB
```

### Startup Modes
- **Online server mode**: Binds to `XLQY_BIND` (default TCP listener behind a TLS reverse proxy like Caddy), enforces `XLQY_WEB_ORIGINS` exact-match browser Origin checks (`src/web_origin/`), and persists state to one SQLite file (`XLQY_STORAGE_URL=sqlite:/var/lib/xlqy/save.sqlite3`, or `--storage-url`). The storage URL is required: only `sqlite:/absolute/path` is accepted, and the server creates the schema (WAL mode) when it starts.
- **Admin tool (`--admin-socket PATH`, off by default, dedicated server only)**: `server admin …` finds, removes and mails items, shows a character and undoes a change while people play, over a private Unix socket ([usage](../admin-tool.md), [design](../design/admin-tool.md)).
- **Teams** (`party.rs`, `party/roster.rs`): a member who goes offline keeps the place; only leaving, being removed, disbanding or deleting the character ends it. `Party::members()` and `member_count()` are the members in the game, so everything that shares, counts or checks a team leaves the others out; `everybody()` and `is_full()` include them and are for the list on the screen and the limit of six. Once a second `PartyList::pass_time` hands the lead of an absent leader to the next member in the game and removes a team in which nobody has been for days. The times are in `data/v3/team.json`.
- **Planned restart**: `server admin restart-notice` tells everybody 5 minutes, 1 minute and 10 seconds before (`world/planned_restart.rs`). Teams are kept in the table `kept_teams` of the save, written by the saver thread when they change (`party/kept.rs`, `world/kept_teams.rs`); the next server takes them all back. The world bosses are kept the same way in `kept_bosses`, written in the transaction of the turn that changed them (`v3_service/kept_bosses.rs`). Whoever paid for a dungeon run has it in the own save while the run is open (`unfinished_run`), and the next server gives the fee back at the login (`dungeon/run_fee.rs`). A payer who lost the connection has a row in the table `kept_run_seats` for the 60 seconds in which the place in the run is kept (`dungeon/run_seats.rs`). A stall that was open at an orderly stop opens again at the first login within 3 minutes (`world/kept_stalls.rs`). The sockets close with code 1012, by which a client knows that it should come back quickly.
- **Desktop local mode (`--desktop-local --strict-accounts`)**: Spawned by `desktop/electron/server_child.js` on loopback (`127.0.0.1`), storing solo saves in a private SQLite database inside the user's app data folder.
- **Simulation clock (engine crate `engine-clock`, realmkit `engine/clock`)**: Supports deterministic virtual time advancement in tests and E2E runs without wall-clock sleeps.

## Gameplay Subsystems (`server/crates/server/src/`)

Server game features are organized across three cooperating layers:
1. **Per-player session handlers (`session/*`)**: Authenticate commands, enforce player-scoped state (lifecycle, PK mode, jump, skill release, equipment refine/upgrade, assistant hooks, instances, trials, team requests, and snapshot projection).
2. **Shared map/world simulation (`world/*`, `movement.rs`, `passability/`)**: Maintain live map entity registries, AOI visibility, obstacle/trap passability, combat & PvP skill rules, NPC navigation, quest target spawns, floor loot projection, and per-minute activity ticks.
3. **Domain feature modules**: Self-contained gameplay rule engines invoked by `session/` and `world/` (see [Backend / Server Game Components](server-game-components.md) for the complete module-by-module backend handbook and "where to edit" guide).

| Domain | Modules | Summary |
|---|---|---|
| **Transport & Encoding** | `ws/`, `snapshot/`, engine crate `engine-net` (`origin`, `serving`, `liveness`, `disconnect`) | Binary WebSocket framing, FlatBuffers snapshot/delta encoding, Origin allowlisting, and runtime no-JSON-serving contract enforcement. |
| **Account & Character Lifecycle** | `session/{lifecycle,new_character,takeover,level_effect}`, `starter_pack/`, `ascension.rs`, `default_quick_bar/` | Login/character selection, duplicate-login takeover, initial gear/skills/quick-bar, leveling curves, and ascension (`飞升`). |
| **World, Movement & Instances** | `world/`, `movement.rs`, `passability/`, `map_transport/`, `teleport/`, `session/{jump,npc_motion,instance}`, `dungeon.rs`, `mount_render/` | Per-map entity registries, grid obstacle/trap checks (`data/maps/obstacles/`), walk/run/jump validation, portals, private instances & Sky Tower (`通天塔`), mount speed/visuals, and AOI visibility. |
| **Combat, Skills & PvP** | `combat/`, `skills/`, `effects.rs`, `death.rs`, `death_scripts.rs`, `recovery.rs`, `potion_scaling.rs`, `session/{pvp,skill_release}`, `world/{combat_rules,pvp_skill,npc_magic_presentation}` | Skill taxonomy & targeting, cast release & cooldowns, buffs/debuffs, monster aggro/respawn, corpse peeling, scaled potion healing, death penalties/revival, and source-parity `切磋` (duel) / `仇杀` (vendetta) PK modes (`docs/design/pvp-duel-vendetta.md`). |
| **Quests & Task IR** | `task_ir/`, `task_state.rs`, `task_objectives.rs`, `npc_task_marks/`, `world/quest_target_spawns.rs` | Deterministic intermediate representation (`data/tasks/task_ir.json`) compiled from original quest scripts, tracking quest state machines, objectives, quest spawns, NPC dialogue branches, and `!`/`?` overhead markers. |
| **AI Assistant (仙侣助手)** | `assistant/` (`decision_clock`, `main_loop`, `combat_driver`, `skill_selection`, `slot_timers`, `medicine`, `meditation`, `pickup`, `protection`, `escape`, `roaming`, `capture`, `companions`, `maintenance`, `filters`, `statistics`), `session/assistant_*` | Server-driven auto-combat, skill/potion slot timers, target acquisition/reacquire, pet tanking, looting, harvesting, maintenance, and manual-input override semantics. |
| **AFK, Progression & Rewards** | `afk/`, `rewards/`, `reward_grant.rs`, `goals/`, `operations/`, `session/operations/`, `world/source_activity_minute/` | Offline settlement, AFK quest loops, daily commissions, activity bar/chests/check-in, weekly/season/achievement rewards, and scheduled event calendar. |
| **Items, Equipment & Economy** | `items.rs`, `item_commands.rs`, `item_extensions.rs`, `item_services/`, `inventory/`, `equipment.rs`, `equipment_lines/`, `equipment_progression/`, `session/{equipment_refine,equipment_upgrade,item_preparation}`, `crafting/`, `gathering/`, `loot.rs`, `shop/`, `direct_trade.rs`, `vending.rs`, `treasure/` | Inventory/storage, equipment tiers/forging/refining/pity/timed scrolls, life skills & gathering, NPC & cash shops, player-to-player direct trade, stalls, loot, and treasure chests. |
| **Companions & Social** | `pets/`, `mounts.rs`, `pet_mount/`, `summons.rs`, `session/{companion_control,trials,team_request}`, `world/companion_control/`, `party.rs`, `guild/`, `social.rs`, `marriage.rs`, `flowers.rs`, `world_chat.rs`, `ranking.rs`, `player_log/` | Pets, mounts, aptitude/tier trials (`灵兽谷`/`御风台`), summons, teams/parties, guilds, friends/enemies, marriage, chat channels, rankings, and player event logs. |
| **Persistence** | `db/`, `storage_snapshot.rs` | Versioned SQLite persistence for accounts, characters, active names, guilds, and atomic save-on-disconnect/shutdown. |

## Related Design Docs
- [Engine Framework Extraction](../design/engine-framework.md) (in progress: generic 2D MMO engine + XLQY game layer)
- [Server Modularization Design](../server-modularization-design.md)
- [State Consistency & Sync](../state-consistency-and-sync.md)
- [Movement Protocol v2](../movement-protocol-v2.md)
- [Skill System Taxonomy](../skill-system-taxonomy.md)
- [AFK Quests & Offline Progression](../afk-quests-and-offline.md)
- [PvP Duel & Vendetta Design](../design/pvp-duel-vendetta.md)
- [Player Monitoring](../design/player-monitoring.md) (the `[act]` operator log and the dashboard that reads it)
