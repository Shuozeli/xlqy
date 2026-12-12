# Client Game Components (`client/` & `web-companion/`)

This document is the practical **client-side game component reference** for `xlqy-game`. It explains how the shared Rust client core, the Bevy/WASM graphical client, and the React web companion divide responsibilities — and **which client component owns each gameplay feature** so you know exactly which crate and module to open.

> For the backend counterpart, see [Backend / Server Game Components](server-game-components.md). For build pipelines, WASM splitting, and i18n tooling, see [Client & Web Companion Architecture](client-and-web.md).

## 1. Client Component Architecture

All gameplay logic lives once in renderer-independent Rust crates (`client/crates/*`). Both the graphical client (`client/src/`, Bevy + egui) and the mobile companion (`web-companion/`, React + Mantine via `web-facade`) consume these shared components.

```mermaid
flowchart TB
    subgraph Shared["Shared Renderer-Free Crates (client/crates/*)"]
        Wire["wire<br/>(FlatBuffers C2s*/S2c* codec)"]
        Core["core<br/>(world state & reducers, navigation,<br/>pk_mode, skill/item/equipment/assistant<br/>models, view projections, i18n)"]
        App["app<br/>(session state machine, UI→C2s command<br/>builders, companions, assistant stats)"]
        Facade["web-facade<br/>(wasm-bindgen bridge)"]
    end

    subgraph BevyClient["Graphical Client Components (client/src/)"]
        Input["Input & Interaction<br/>(action_dispatch, entity_interaction,<br/>control_state, corpse_peeling, item_preparation)"]
        Motion["Movement & Camera<br/>(movement_sync/: map_grid, local_route,<br/>walker, jump, camera)"]
        Render["World Rendering, VFX & Audio<br/>(game_render/: map, actors, cast_motion,<br/>hurt_numbers, vfx, weather, world_sync;<br/>presentation, resource_presentation, music)"]
        UI["Screen UI & HUD<br/>(screen_ui/: session, hud/*, feature panels,<br/>window_stack, ime, image_locale; game_ui, source_font)"]
        CliAssist["Client Assistant & Runtime<br/>(assistant/, platform/package_assets,<br/>runtime/, action_observation)"]
    end

    subgraph WebComp["Mobile Web Companion (web-companion/src/ui/)"]
        ReactUI["Mantine Feature Views<br/>(login, character, navigation, tasks, items,<br/>store, assistant, welfare, social, chat, log)"]
    end

    Wire <--> App
    Core <--> App

    Input --> App
    Input --> Motion
    UI --> App
    CliAssist --> App
    App --> Motion
    Core --> Motion
    Core --> Render
    Core --> UI
    Core --> CliAssist
    Motion --> Render
    CliAssist --> Render

    App --> Facade
    Core --> Facade
    Facade --> ReactUI
```

### Bevy Frame Execution Order (`client/src/main.rs`)
- **Engine setup (`platform/engine_plugins/`)**: Configures `DefaultPlugins`, silences non-applicable WebGL2 warnings, and caps GPU texture uploads to `24 MiB/frame` (`UPLOAD_BYTES_PER_FRAME`) so streamed map tiles/sprite sheets don't hitch while walking.
- **Registered plugins**: `GameRenderPlugin`, `GameUiPlugin`, `ScreenUiPlugin`, `MovementPlugin`.
- **`PreUpdate` (chained)**: `advance_render_timeline` → `control_state::observe_control_state` → `resource_presentation::advance_resource_preparation` → `item_preparation::advance_item_preparation` → `preparation_lifecycle::retire_orphaned_preparation`.
- **`Update` (chained)**: `session_state_system` → `ws_drain` → `screen_fade_system` → `expire_guild_capabilities` → `console_drain` → `ui_state_system` (before `WorldFrameSet::Movement`) → `floater_age` (after `WorldFrameSet::Movement`) → `ws_send`, plus `music::music_system`.

---

## 2. Shared Client Logic Components (`client/crates/`)

Changes here automatically apply to **Desktop (Electron)**, **Full Web (Bevy WASM)**, and **Web Companion (Mobile)** unless overridden by a surface.

### A. `client/crates/core/src/` (Serde-Free Game State & Rules)
| Module(s) | Game Features Handled |
| --- | --- |
| `world.rs`, `world/{quest,skill}.rs`, `model.rs`, `model/window_names.rs`, `reduce.rs`, `event.rs`, `sim.rs` | Canonical client world snapshot state (hero, remote actors, NPCs, monsters, floor items, inventory, quests, skills) and `S2c*` event reducers |
| `movement.rs`, `navigation/` (`navigator`, `portal_route`, `route_frame`, `run_destination`, `snapshot_policy`, `source_path`, `interaction`), `jump/`, `server_motion.rs`, `remote_motion.rs`, `motion_lifecycle/` | Client-side route state, cross-map portal chaining, local-vs-server position reconciliation, jump state, and remote entity motion interpolation |
| `pk_mode.rs`, `skill_targeting/`, `skill_presentation/`, `skill_progress/`, `skill_view.rs`, `action_feedback/`, `appearance_action/` | Client mirror of `IsCanPk` (`can_pk` for click-to-attack vs. follow), skill range/target checks, cooldown/cast projections, combat feedback, and appearance actions |
| `dialogue/`, `task_npc_links/`, `task_query/`, `npc_task_marks.rs`, `npc_search/` | NPC dialogue option models, clickable quest-to-NPC auto-walk links, task log queries, overhead `!`/`?` state, and NPC search index |
| `item_catalogue/`, `item_hint/`, `view/{item_tooltip,tooltip_stats}.rs`, `equipment_progression/`, `equipment_refine/`, `equipment_upgrade/` | Item lookup, rich equipment/item tooltips, stat diff previews, and refining/upgrading view models |
| `shop/`, `craft_start.rs`, `map_resource/` | NPC/cash shop catalogues, crafting launch state, and harvestable map resource state |
| `assistant/` (`basic`, `chat`, `decision`, `escape`, `filters`, `items`, `lifecycle`, `medicine`, `meditation`, `model`, `observation`, `projection`, `protection`, `quick_slots`, `runtime_text`, `statistics`, `target`, `tasks`, `window`) | Full `仙侣助手` client configuration model, validation, quick-slot projection, runtime status text, and statistics view models |
| `daily_panel/` | 每日日常 panel: today's cards, the silent 活动大使 answers, the week calendar and the explainer pages |
| `afk.rs`, `welfare.rs`, `activity_shortcuts/` | AFK quest/offline status, welfare/check-in/activity bar state, and minimap activity shortcut badges |
| `team_hud/`, `team_modes/`, `chat_route.rs`, `chat_player_menu/`, `nearby_roster/`, `online_presence/`, `player_menu/`, `ranking/`, `player_log/`, `view/{friend,system}.rs`, `experience.rs`, `stat.rs` | Party HUD & loot/follow modes, chat channel routing, nearby actor list, player context menu, friends/ranking/player log views, EXP & stat formatting |
| `i18n/`, `text.rs`, `source_bytes.rs` | Compile-time `zh`/`en` localization tables, entity name lookups, and text helpers |

### B. `client/crates/app/src/` (Session & Command Orchestration)
| Module(s) | Game Features Handled |
| --- | --- |
| `session/` (`model`, `event`, `update`, `play_mode`, `reconnect`) | Connection state machine, online vs. offline solo play mode, reconnect backoff, kicked/logout handling |
| `command/` (`model`, `from_ui`, `from_ui_args`, `dialogue`, `validation`) | Converts UI intents into validated `C2s*` FlatBuffers commands |
| `companions/` (`model`, `pointer`) | Tracks active pet/mount/summon handles and routes companion commands |
| `assistant_statistics/` (`command`) | Requests and aggregates AI assistant efficiency/statistics telemetry |

### C. `client/crates/wire/` & `client/crates/web-facade/`
- **`wire`**: Generated FlatBuffers codecs from `schema/protocol/*.fbs` and binary WebSocket frame helpers.
- **`web-facade`**: Thin `wasm-bindgen` API exposing `app`/`core` commands and typed view projections to `web-companion/` without duplicating gameplay rules in TypeScript.

---

## 3. Graphical Client Game Components (`client/src/`)

### A. Input, Targeting & Gameplay Interaction
| Module(s) | What It Handles |
| --- | --- |
| `action_dispatch.rs` | Dispatches hotkeys, quick-bar keys (`1–0`, `F1–F8`), skill triggers, and UI action buttons into typed commands |
| `entity_interaction.rs` | World click resolution: ground click-to-move, NPC dialogue, monster attack, loot pickup, harvest nodes, and player click-to-attack vs. follow (via `xlqy_core::pk_mode::can_pk`) |
| `control_state/` | Tracks active interaction mode (target selection, skill targeting cursor, logout 6s countdown & cancellation) |
| `corpse_peeling/` | Approaches and peels monster corpses (`剥皮`) with source-parity range checks |
| `item_preparation/`, `preparation_lifecycle/` | Multi-step item usage/preparation timing and automatic retirement of orphaned preparations |
| `console_commands/` | Debug/developer console commands (equipment/item use, diagnostics) |

### B. Local Movement, Pathfinding & Camera (`movement_sync/`)
| Module(s) | What It Handles |
| --- | --- |
| `plugin.rs`, `walk_system.rs`, `walker.rs`, `run_lifecycle.rs`, `run_speed/` | `MovementPlugin` hero walk/run stepping, speed sync, and run finish transitions |
| `map_grid.rs`, `local_route.rs` | Client-side obstacle grid loading and local A* pathfinding for instant click-to-move feedback |
| `path_request.rs`, `path_reply.rs`, `move_result.rs`, `motion_frame/`, `local_pose/` | Synchronizes local routes with server path replies and reconciles authoritative snapshots |
| `jump/`, `direction.rs`, `peer_manual_path/` | Alt+click jump arc interpolation, 8-direction facing, and smooth remote player movement |
| `camera.rs` | 2D follow camera clamped to active map dimensions |

### C. World Rendering, Actors, Animation, VFX & Audio
| Module(s) | What It Handles |
| --- | --- |
| `game_render/map/`, `game_render/weather/` | Isometric/2D map tile rendering, culling, and map weather overlays |
| `game_render/actors/` | Actor entity rendering: depth sorting (`scene_order/`), paperdoll cloth & mount overlays (`cloth_effect/`), overhead name/guild/PK labels (`name_label.rs`), overhead `!`/`?` quest markers (`task_mark/`), HP bars (`life_number/`), death & corpse fade (`local_death/`, `corpse_fade/`), animation clocks (`pose_clock/`), remote actions (`remote_action/`), and per-action sprite prefetching (`locomotion_prefetch`, `attack_prefetch`, `spell_prefetch`, `gather_prefetch`, `mine_prefetch`, `jump_prefetch`, `sit_prefetch`, `summon_prefetch`) |
| `game_render/{actor_frame_intent,frame_schedule,frame_fallback,sprite,same_visual,prepared_images,preload}` | Frame selection, animation scheduling, graceful placeholder fallbacks while assets stream, and texture caching |
| `game_render/{cast_motion,local_swing,hurt_numbers,selection_highlight}`, `player/cast_animation.rs` | Melee swing motion, spell casting animations, floating damage/heal numbers, and target selection highlight |
| `game_render/vfx/`, `presentation/` | Spell VFX placement (`placement.rs`), ground click marker (`click_marker.rs`), map animated effects (`map_presentation.rs`), VFX sound effects (`sound.rs`), and presentation manifests |
| `resource_presentation/` | Visual rendering and preparation animation for harvestable herbs, ore veins, and map objects |
| `game_render/world_sync/` | Reconciles `xlqy_core` world snapshot entities into Bevy ECS entities every frame |
| `music/` | Per-map background music track lookup (`track.rs`) and audio playback (`player.rs`) |

### D. Screen UI, HUD & Windows (`screen_ui/`, `game_ui/`, `ui/`, `source_font/`)
| Module(s) | What It Handles |
| --- | --- |
| `screen_ui/session/` | Pre-game screens: login, online/offline play-mode toggle, character select, and character creation with animated previews |
| `screen_ui/daily_panel/` | 每日日常 panel (今日 / 日历 / 说明) in the shared glass style |
| `screen_ui/hud/` | Persistent in-game HUD: `status/` (HP/MP/EXP, PK mode menu), `minimap/`, `location/`, `activity_shortcuts/`, `quick_items/` (quick-key bar), `action_buttons.rs`, `assistant_button/`, `cast/` (cast bar), `cooldown_clock/`, `chat/`, `team_list/`, `player_menu/`, `tooltip.rs`, `popups.rs`, `server_label/` |
| `screen_ui/` feature panels | `character/` (stats, gear, pets, mounts), `inventory/`, `storage/`, `skills/`, `tasks/`, `dialogue/`, `npc_search/`, `shop/`, `life_skill/`, `equipment_refine/`, `equipment_upgrade/`, `trade/`, `vending/`, `assistant/`, `social/`, `guild/`, `ranking/`, `player_log/`, `system/`, `level_tip/`, `standby.rs` |
| `screen_ui/{window_stack,root,frame,cursor,ime,fade,image_locale,asset_progress,texture_warm}`, `game_ui/`, `ui/`, `source_font/` | Window z-ordering & drag-and-drop cursor container, classic UI skinning, CJK IME support, screen fades, localized UI image swapping (`zh`/`en`), streaming progress bar, and bitmap/CJK font rendering |

### E. Client Assistant, Platform & Diagnostics
| Module(s) | What It Handles |
| --- | --- |
| `assistant/` (`config_file`, `config_import`, `lifecycle`, `status`, `statistics`, `ui`) | Local assistant profile persistence/import, client lifecycle sync, and assistant UI bridge |
| `platform/package_assets/`, `runtime/asset_loading.rs`, `runtime_config/` | On-demand binary content-index (`content-index-<hash>.bin`) asset fetching, endpoint/play-mode config resolution |
| `runtime/{inbox,latency,reconnect,locale_pref,guild_capabilities}` | Async WS inbox draining, ping/RTT tracking, reconnect timers, locale persistence, and guild permission cache |
| `action_observation/`, `game_render/{assistant_observation,server_prompt_observation,sprite_crop_observation}` | Structured render/UI observation hooks for automated browser & visual E2E tests |

---

## 4. Web Companion Components (`web-companion/src/`)

A lightweight React + TypeScript + Mantine client built on `client/crates/web-facade` (no map/sprite downloads):

| Path (`web-companion/src/ui/`) | Game Features Handled |
| --- | --- |
| `login/`, `characters/`, `character/` | Account login, character select/create, attributes, equipped gear, pets & mounts |
| `navigation/` | Current map info, nearby NPCs/monsters/players (with `[切磋]`/`[仇杀]` badges), portals, and auto-walk |
| `tasks/` | Active/available quest list, NPC dialogue UI, and one-tap quest navigation |
| `items/`, `store/` | Bag/storage management, item tooltips/actions, NPC shops, and cash shop |
| `assistant/` | Mobile control panel for `仙侣助手` configuration, toggles, and statistics |
| `welfare/` | Activity bar, daily check-in, AFK/offline rewards, weekly goals, and seasons |
| `social/`, `chat/`, `log/` | Friends/enemies, team/guild controls, PK mode switcher, multi-channel chat, and player log |
| `shell/`, `overlays/`, `feedback/`, `icon/` | Mobile layout shell, modal overlays, logout countdown & notices, item/skill icon rendering |

---

## 5. Quick "Where to Edit" Client Cheat Sheet

| If you want to change... | Shared Logic (`client/crates/`) | Graphical Client (`client/src/`) | Web Companion (`web-companion/src/ui/`) |
| --- | --- | --- | --- |
| Login, char select, or play-mode switching | `app/src/session/` | `screen_ui/session/` | `login/`, `characters/` |
| Click-to-move, pathfinding, jumping, or camera | `core/src/{movement,navigation,jump}` | `movement_sync/` | `navigation/` |
| Clicking entities / PK attack vs. follow | `core/src/pk_mode.rs` | `entity_interaction.rs`, `control_state/` | `navigation/`, `social/` |
| Skill targeting, cast bar, cooldowns, or VFX | `core/src/skill_*` | `action_dispatch.rs`, `game_render/{cast_motion,vfx}`, `screen_ui/{skills,hud/cast}` | `overlays/`, `feedback/` |
| Actor sprites, mounts, paperdoll, or overhead labels/marks | `core/src/{appearance_action,npc_task_marks}` | `game_render/actors/` | *(text-only)* |
| Quests, NPC dialogue, or auto-walk task links | `core/src/{dialogue,task_npc_links,task_query}`, `app/src/command/dialogue.rs` | `screen_ui/{dialogue,tasks,npc_search}` | `tasks/` |
| Inventory, tooltips, equipment refine/upgrade | `core/src/{item_*,equipment_*}`, `core/src/view/item_tooltip.rs` | `screen_ui/{inventory,storage,equipment_*}`, `item_preparation/` | `items/` |
| Shops, crafting, gathering, trade, or stalls | `core/src/{shop,craft_start,map_resource}` | `screen_ui/{shop,life_skill,trade,vending}`, `resource_presentation/` | `store/` |
| AI Assistant (`仙侣助手`) UI or profiles | `core/src/assistant/`, `app/src/assistant_statistics/` | `assistant/`, `screen_ui/assistant/` | `assistant/` |
| HUD bars, minimap, quick-bar, or chat | `core/src/{chat_*,team_hud,activity_shortcuts,welfare}` | `screen_ui/hud/` | `shell/`, `chat/`, `welfare/` |
| Asset streaming, BGM, or English/Chinese i18n | `core/src/i18n/` | `platform/package_assets/`, `music/`, `screen_ui/image_locale.rs` | `app/` + `web-facade` |
