# Backend / Server Game Components (`server/crates/server/src/`)

This document is the practical **backend game component reference** for `xlqy-game`. It explains how the authoritative server boots, how a player command flows through the runtime, and **which server component owns each gameplay feature** so you can jump straight to the right module when building or debugging backend logic.

> For the client-side counterpart, see [Client Game Components](client-game-components.md). For workspace crates, deployment modes, and transport infrastructure, see [Authoritative Server Architecture](server.md).

## 1. Server Component Architecture

The server (`server/crates/server/src/`) is organized around **components**, not a monolithic loop: an edge transport/snapshot layer, a per-player session coordinator, a shared spatial world, seven interacting gameplay component groups, and shared runtime infrastructure (`simulation_clock`, fail-closed `data/` catalogues, and `db/`).

```mermaid
flowchart TB
    subgraph Edge["Network & Encoding Boundary"]
        WS["ws/ + engine-net (origin, serving)<br/>(Binary FlatBuffers /ws, Origin allowlist)"]
        Snap["snapshot/<br/>(S2cWorldSnapshot, deltas, sprite_catalogue)"]
    end

    subgraph Coordinator["Per-Player Session Layer (session/)"]
        SessLife["lifecycle / takeover / new_character<br/>(auth, char select, starter_pack, ascension)"]
        SessCmd["Command & Feature Handlers<br/>(pvp, jump, skill_release, equipment_*,<br/>instance, trials, assistant_*, operations)"]
    end

    subgraph Spatial["World & Spatial Simulation"]
        World["world/<br/>(maps, AOI, NPC/monster registries,<br/>floor_projection, quest_target_spawns)"]
        Move["movement + passability/ + teleport/<br/>(obstacles, traps, portals, map_transport)"]
        Inst["dungeon + session/instance<br/>(private instances & Sky Tower)"]
    end

    subgraph Gameplay["Gameplay Feature Components"]
        Combat["Combat, Skills & PvP<br/>(combat, skills, effects, recovery,<br/>potion_scaling, death/death_scripts, pvp)"]
        Quest["Quests & NPCs<br/>(task_ir, task_state,<br/>task_objectives, npc_task_marks)"]
        Economy["Items, Equipment & Economy<br/>(inventory, items*, equipment*,<br/>loot, treasure, shop, crafting,<br/>gathering, direct_trade, vending)"]
        Companions["Companions<br/>(pets, mounts/mount_render,<br/>pet_mount, summons, companion_control)"]
        Assistant["AI Assistant (仙侣助手)<br/>(assistant/: decision_clock, combat_driver,<br/>skill_selection, slot_timers, medicine,<br/>pickup, maintenance, stats)"]
        Progression["AFK, Welfare & Live Ops<br/>(afk, rewards, reward_grant,<br/>goals, operations/calendar)"]
        Social["Social & Observability<br/>(party, guild, social, marriage,<br/>flowers, world_chat, ranking, player_log)"]
    end

    subgraph Infra["Shared Runtime Infrastructure"]
        Clock["simulation_clock<br/>(system or deterministic virtual clock)"]
        Data["Typed data/ Catalogues<br/>(items, skills, Task IR, obstacles,<br/>drops, shops, PK rules, goals)"]
        DB["db/ + storage_snapshot::SnapshotSink<br/>(one SQLite file, local and online)"]
    end

    WS <-->|"C2s* / S2c*"| SessLife
    WS -->|"C2s* commands"| SessCmd
    Snap -->|"S2c* frames"| WS

    SessLife --> World
    SessLife --> DB
    SessCmd --> Spatial
    SessCmd --> Gameplay
    World --> Snap
    SessCmd --> Snap

    World <--> Move
    World <--> Inst
    World <--> Combat
    World <--> Companions

    Combat -->|"drops & penalties"| Economy
    Combat -->|"PK/team/guild checks"| Social
    Combat -->|"kill objectives"| Quest
    Quest -->|"grants & spawns"| Economy
    Quest -->|"quest spawns"| World
    Companions -->|"mount 60→90 lines"| Economy
    Progression -->|"offline/welfare grants"| Economy
    Progression -->|"AFK/activity quests"| Quest

    Assistant --> Combat
    Assistant --> Move
    Assistant --> Economy
    Assistant --> Quest
    Assistant --> Companions

    Gameplay --> Data
    Spatial --> Data
    Gameplay --> Clock
    Spatial --> Clock
    Gameplay --> DB
    Social --> DB
```

## 2. Runtime Guarantees & Boot Invariants (`runtime.rs`, `world.rs`)

- **Fail-closed catalogue loading (`runtime::run_server`)**: Before `ws/` accepts connections, all runtime declarations under `--data` (`data/`) are validated and compiled into typed catalogues (`actor_sprites`, `mount_render`, `npc_templates`, `TaskIrCatalogue`, `TaskObjectiveCatalogue`, `SkillCatalogue`, `SourceDropCatalogue`, `SourceDeathScriptCatalogue`, `ItemCatalogue` + `potion_scaling`, `PetCatalogue`, `ShopCatalogue`, `CraftingCatalogue`, `PetMountRules`, `EquipmentLineCatalogue`, `GoalRules`, `MarkCatalogue`, `EventCalendar`, `PkRules`, `RefineRules`, `SourceGatheringCatalogue`, `SourceFlowerCatalogue`, `PassabilityMap`, `SourcePortalCatalogue`, `MountCatalogue`). The server never reads `assets/`.
- **Single task authority**: `task_ir::TaskIrCatalogue` + `task_objectives::TaskObjectiveCatalogue` are the sole quest/dialogue authority; historical `data/quests` exports are not loaded and unmapped NPCs fail closed to an ordinary greeting.
- **Shared progression table**: `equipment_lines::EquipmentLineCatalogue` also installs mount 60→90 upgrade lines via `install_mount_lines(&pet_mount_rules, &items)`.
- **AOI & broadcast bounds (`world.rs`)**: Entity introduction (`SendMapNpc`) uses `1024 × 768` (refreshed every `512 × 384`); player Run/Stand broadcast (`BroadCastMap`) uses `1280 × 960`.
- **Non-blocking persistence & deterministic clock**: storage calls made without a world lock run on the blocking pool (`runtime::storage_blocking`); the disconnect save writes after releasing the world lock (`session::save_and_unregister_online_player`); `storage_snapshot::SnapshotSink` flushes snapshots asynchronously; all timers read `SharedSimulationClock` (engine crate `engine-clock`).

---

## 3. Backend Game Component Catalog

### A. Account, Character Lifecycle & Persistence
| Module(s) | Game Features Handled | Key Notes & Data Inputs |
| --- | --- | --- |
| `ws.rs`, `ws/`, `web_origin/`, `serving_contract.rs` | WebSocket accept, exact-match browser Origin check, binary-only framing, no-JSON contract guard | Rejects text WS frames and JSON responses |
| `session/lifecycle/`, `session/takeover/`, `session/status_strip/` | Login, character list/select, entering/leaving world, duplicate-login takeover, disconnect save | Coordinates clean flush to `db/` before release |
| `session/new_character/`, `starter_pack/`, `default_quick_bar/` | New character creation, starting map/stats, starter pack (`contents`, `open`, `skills`), default quick-bar slots | Gives new players initial gear/skills cleanly |
| `ascension.rs`, `session/level_effect/`, `session/gain_messages.rs` | Leveling curves, ascension (`飞升`), level-up visual/chat notifications, gain messages | Updates derived stats and notifies nearby players |
| `db.rs`, `db/`, `storage_snapshot.rs` | Account/character/guild/ledger persistence in one SQLite file (`sqlite:` storage URL), durable restore command draining | Same SQLite engine runs desktop solo and online server |

### B. World, Maps, Movement, Passability & Instances
| Module(s) | Game Features Handled | Key Notes & Data Inputs |
| --- | --- | --- |
| `world.rs`, `world/npc_navigation/`, `world/floor_projection.rs`, `world/quest_target_spawns.rs` | Live map registries, NPC/monster AI & roaming, floor loot visibility, quest-triggered monster spawns | Central mutable state behind `SharedWorld` |
| `movement.rs`, `passability/`, `session/npc_motion.rs`, `session/speed_announcement.rs` | Walk/run stepping, obstacle grid collision (`client_obstacles*`), trigger traps (`client_traps*`), route stepping (`source_route_step.rs`), run speed sync | Reads `data/maps/obstacles/`; authoritative position owner |
| `session/jump/` | Alt+click jump validation, landing tile passability, jump cooldown/duration | Prevents jumping through blocked cells or out of bounds |
| `map_transport/`, `teleport/` | Map portals, ferries, return/city scrolls, cross-map teleports | Uses `SourcePortalCatalogue` from `data/` |
| `dungeon.rs`, `session/instance.rs` | Private dungeon instances and Sky Tower (`通天塔`): `enter_tower`, `leave_tower`, `refresh_tower_progress`, `tower_top_ten` | Isolated per-player/party map instances |
| `snapshot.rs`, `snapshot/` | Builds `S2cWorldSnapshot`, sprite/appearance metadata (`sprite_catalogue.rs`, `appearance_extra.rs`), and incremental world views | Reads `data/sprites/actor_sprites.json` |

### C. Combat, Skills, Effects, Death & PvP
| Module(s) | Game Features Handled | Key Notes & Data Inputs |
| --- | --- | --- |
| `combat.rs`, `combat/`, `world/combat_rules.rs` | Damage formulas, basic attacks, crit/rebound, monster aggro/leashing, pet tanking, single `combat::can_damage` PvP gate | Shared gate for basic attacks, pets, summons, skills, and rebounds |
| `skills.rs`, `skills/`, `session/skill_release/`, `world/npc_magic_presentation.rs` | Skill catalogue, cast timing, cooldowns, proficiency leveling, AoE/line geometry, NPC spell presentation | Reads `data/skills/` |
| `effects.rs`, `recovery.rs`, `potion_scaling.rs` | Buffs/debuffs, periodic HP/MP regen, meditation, level-scaled potion healing | Potion scaling loaded alongside `ItemCatalogue` |
| `session/pvp.rs`, `world/pvp_skill.rs`, `social.rs` (`PkRules`) | `和平` / `切磋` (duel) / `仇杀` (vendetta) PK modes, 180s switch cooldown, PK value, red-name/wanted/exile (`桃花岛`), level-30/guild/partner/arena guards | Reads `data/social/pk.json` (fail closed) |
| `death.rs`, `death_scripts.rs` | Player & monster death, XP/item death penalties, 6-level exemption & `替身符`, corpse decay, revival, NPC death scripts | Uses `SourceDeathScriptCatalogue` |

### D. Quests, Task IR & NPC Interaction
| Module(s) | Game Features Handled | Key Notes & Data Inputs |
| --- | --- | --- |
| `task_ir.rs`, `task_ir/` | Deterministic quest/dialogue script VM (`source_if.rs`, `exp_pill.rs`, `ouyezi_upgrade.rs`, `free_guild_creation.rs`, `solo_team_gate.rs`, `item_origin.rs`) | Reads `data/tasks/task_ir.json`; sole dialogue/quest authority |
| `task_state.rs`, `task_objectives.rs` | Active/completed quest state machine, kill/collect/talk objective counters, turn-in checks | Validates step requirements against `TaskObjectiveCatalogue` |
| `npc_task_marks/` | Computes overhead `!` (offer) and `?` (turn-in/in-progress) marks per player | Loaded from `MarkCatalogue` (`TaskNPC` / `VIP` tables) |

### E. Items, Equipment Progression, Loot & Economy
| Module(s) | Game Features Handled | Key Notes & Data Inputs |
| --- | --- | --- |
| `items.rs`, `item_commands.rs`, `item_extensions.rs`, `item_services/`, `inventory/`, `session/item_preparation/` | Bag/storage slots, stacking, item binding, overflow (`source_overflow.rs`), consumable use, item preparation | Reads `data/items/catalogue.fbs` + item declarations |
| `equipment.rs`, `equipment_lines/`, `equipment_progression/`, `session/{equipment_refine,equipment_upgrade}` | Equip/unequip slots, stat aggregation, tier upgrade lines (`catalogue.rs`, `plan.rs`), forging (`forge.rs`), refining (`洗练`, `refine.rs`), enhancement pity (`enhance_pity.rs`), timed scroll effects (`timed_effects.rs`) | Also hosts mount 60→90 upgrade lines |
| `loot.rs`, `treasure/`, `session/treasure/` | Monster drop rolls (`SourceDropCatalogue`), floor item ownership/expiry, treasure chests & caves (`policy.rs`, `reward.rs`) | Authoritative drop & chest reward generation |
| `shop.rs`, `shop/`, `session/source_receipt_context` | NPC buy/sell (`inventory_sale.rs`), cash shop (`元宝`), remake shop changes and never-sell list (`data/items/shop_changes.json`), assistant supply catalogue | Validates currency & bag capacity before mutating |
| `crafting.rs`, `crafting/`, `gathering.rs`, `gathering/` | Life-skill crafting recipes & proficiency (`CraftingCatalogue`), herb/ore gathering (`SourceGatheringCatalogue`) | Reads `data/` crafting & gathering tables |
| `direct_trade.rs`, `vending.rs` | Player-to-player atomic trade windows and player stalls (vending) | Prevents duplication across simultaneous inventory mutations |

### F. Pets, Mounts, Summons & Trials
| Module(s) | Game Features Handled | Key Notes & Data Inputs |
| --- | --- | --- |
| `pets.rs`, `pets/` | Pet catalogue, taming/summoning/dismissing, pet combat & services (`services.rs`) | Reads `PetCatalogue` |
| `mounts.rs`, `mount_render/` | Mount activation, speed bonus, rider anchor/render metadata, dismount on map/combat rules | Validates mounts against `ItemCatalogue` |
| `pet_mount/`, `session/trials.rs` | Pet aptitude (`资质`), mount tier/level upgrades (`progression.rs`), spirit spring recovery (`spring.rs`), `灵兽谷` / `御风台` trials (`trials.rs`) | Reads `PetMountRules` |
| `summons.rs`, `world/companion_control/`, `session/companion_control/`, `world/owned_follow.rs` | Combat summons and unified pet/summon targeting and stance. `owned_follow.rs` keeps an idle pet or summon beside its owner on the 40 ms movement frame: a deliberate change from the original, which followed only beyond 400 x 300 | Shared companion combat hooks |

### G. AI Assistant (`仙侣助手`)
| Module(s) | Game Features Handled | Key Notes & Data Inputs |
| --- | --- | --- |
| `assistant/decision_clock.rs`, `assistant/main_loop/`, `assistant/profile.rs`, `assistant/auto_open/` | Tick scheduling, profile persistence, assistant start/stop lifecycle, auto-open triggers | Server-driven so mobile/desktop behave identically |
| `assistant/combat_driver.rs`, `assistant/skill_selection.rs`, `assistant/slot_timers/` | Target selection, pursuit, fixed-slot skill timers, support/buff cadence | Respects manual player input overrides |
| `assistant/medicine/`, `assistant/meditation/`, `assistant/protection/`, `assistant/escape/` | Auto-HP/MP potion thresholds, meditation recovery, danger protection, escape/return | Reads scaled potion & recovery rules |
| `assistant/pickup/`, `assistant/resource_observation.rs`, `assistant/resource_competition.rs`, `assistant/filters/` | Floor loot pickup, herb/ore harvesting, multi-player node contention, item filter rules | Enforces pickup guards and multiplayer fairness |
| `assistant/roaming/`, `assistant/capture.rs`, `assistant/companions.rs`, `assistant/maintenance/`, `assistant/chat/`, `assistant/efficiency.rs`, `assistant/statistics.rs` | Area roaming, pet capture, companion care, resupply/repair, auto-chat, efficiency stats | Session hooks live in `session/assistant_*` |

### H. AFK, Offline Progression, Welfare, Goals & Live Ops
| Module(s) | Game Features Handled | Key Notes & Data Inputs |
| --- | --- | --- |
| `afk/` | AFK quest catalogue (`quest_catalogue.rs`), daily commissions (`commissions.rs`), activity quests (`activity.rs`), offline settlement (`offline.rs`), status reporting | Settles elapsed offline progress deterministically |
| `rewards/`, `reward_grant.rs`, `world/source_activity_minute/` | Activity bar (`活跃度`), daily chests (account-limited via ledger), daily check-in (`签到`), weekly `元宝` cap, max-level EXP→`元神`, remote Activity Ambassador (`ambassador.rs`), audit ledger (`ledger.rs`) | Today's chest claimers reload from DB on restart |
| `goals/` | Weekly activity milestones, season track, and achievements (`GoalRules`) | Fail-closed JSON declaration loaded at boot |
| `operations/`, `session/operations/` | Scheduled event calendar (`calendar.rs`), multiplier windows, GM commands | Gates minute-script events |

### I. Social, Guild, Chat, Rankings & Player Logs
| Module(s) | Game Features Handled | Key Notes & Data Inputs |
| --- | --- | --- |
| `party.rs`, `session/team_request.rs` | Party creation, invites, follow/loot modes, shared EXP, team-first PK exemptions | Stored in `PartyList` on `World` |
| `guild.rs`, `guild/` | Guild registry, creation, roles/permissions, member list, guild PK protection | Loaded into `GuildRegistry` on boot and persisted to `db/` |
| `social.rs`, `marriage.rs`, `flowers.rs`, `world_chat.rs` | Friends, enemies (`仇人`), blacklists, marriage, flower gifts (`SourceFlowerCatalogue`), chat channels | Channels: world, map, team, guild, whisper, system |
| `activity_log.rs` | Operator log for the player dashboard: `[act]` presence lines (map, position, life, mana, command counts) | Only watches. Every 5 s when active, 60 s idle, `end=1` last. Chat is never logged, not even counted. Contract: [operations.md](operations.md) |
| `ranking.rs`, `player_log/` | Leaderboards and structured per-player event/combat/reward log (`requests.rs`, `watch.rs`) | Feeds both desktop and web companion log views |

---

## 4. Quick "Where to Edit" Backend Cheat Sheet

| If you want to change... | Start here (`server/crates/server/src/`) |
| --- | --- |
| Login, character select, disconnect/save behavior | `session/lifecycle/`, `session/takeover/`, `db/` |
| Movement speed, collision, traps, or jumping | `movement.rs`, `passability/`, `session/jump/` |
| Portals, teleports, or Sky Tower / dungeon instances | `teleport/`, `map_transport/`, `dungeon.rs`, `session/instance.rs` |
| Damage math, monster AI, or basic attack targeting | `combat.rs`, `world/combat_rules.rs`, `world.rs` |
| Skill cooldowns, AoE geometry, or spell casting | `skills.rs`, `session/skill_release/`, `world/npc_magic_presentation.rs` |
| PvP `切磋` / `仇杀` rules, red name, or death penalty | `session/pvp.rs`, `world/pvp_skill.rs`, `combat.rs`, `death.rs` |
| NPC dialogue, quest branching, or `!`/`?` task marks | `task_ir/`, `task_state.rs`, `task_objectives.rs`, `npc_task_marks/` |
| Bag/storage rules, item use, or scaled potions | `inventory/`, `items.rs`, `item_commands.rs`, `potion_scaling.rs` |
| Equipment tiers, forging, refining (`洗练`), or pity | `equipment.rs`, `equipment_lines/`, `equipment_progression/`, `session/equipment_*.rs` |
| Shops, crafting, gathering, trade, or vending stalls | `shop/`, `crafting/`, `gathering/`, `direct_trade.rs`, `vending.rs` |
| Pets, mounts, summons, or `灵兽谷`/`御风台` trials | `pets/`, `mounts.rs`, `pet_mount/`, `summons.rs`, `session/trials.rs` |
| AI Assistant (`仙侣助手`) logic or slot timers | `assistant/` + matching `session/assistant_*.rs` |
| AFK quests, offline settlement, welfare, or events | `afk/`, `rewards/`, `goals/`, `operations/` |
| Party, guild, friends/enemies, chat, or player logs | `party.rs`, `guild/`, `social.rs`, `world_chat.rs`, `player_log/` |
| What operators see of players (presence lines) | `activity_log.rs` (called from `ws/session_handler.rs` and `ws.rs`), then `ops/player-dashboard/` |
| What fields are sent to clients in snapshots | `snapshot.rs`, `snapshot/`, plus `schema/protocol/*.fbs` |
