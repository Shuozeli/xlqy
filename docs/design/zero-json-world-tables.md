# Zero-JSON Static World & Rules Tables (`world_tables.fbs`)

## Overview

`data/world_tables.fbs` is an offline-compiled, server-only FlatBuffers bundle that replaces startup JSON parsing for **50 static world catalogues and declarative gameplay rule files** (`27.76 MiB` of JSON → `4.76 MiB` typed FlatBuffers, **17.1%** of original size, **5.84×** smaller).

- **Schema**: `schema/protocol/world_tables.fbs` (`namespace xlqy3.world_tables`, `file_identifier "XWT1"`, `root_type WorldTables`).
- **Compiler**: `tools/tablec` (`xlqy3-tablec`), using `flatc-rs-compiler = "0.3.1"` and `flatbuffers = "26.12.11"`.
- **Integrity**: Every compiled source JSON file is pinned in `WorldTables.manifest` with its `relative_path`, `sha256`, `fnv1a64`, and `byte_len`. Running `xlqy3-tablec --data-dir data --out data/world_tables.fbs --check` verifies byte-for-byte freshness in CI.
- **No embedded JSON**: Every single field is represented by typed FlatBuffers tables, structs, enums, or vectors. High-cardinality catalogues (`NpcTemplate`, `FixedSpawnRecord`, `PopulationSpawnRecord`, `SourceDrop`, `DeathScript`, `ActorSprite`) share a deduplicated `strings` pool (index `0 = ""`), and fixed/population map spawns use packed FlatBuffers `struct`s for zero-vtable storage.

## Commands

```bash
# Recompile data/world_tables.fbs from data/**/*.json
cd tools/tablec
cargo run --release -- --data-dir ../../data --out ../../data/world_tables.fbs

# Deterministic CI freshness check
cargo run --release -- --data-dir ../../data --out ../../data/world_tables.fbs --check

# Full verification + 50-file round-trip + fail-closed corruption tests
cargo test --release
```

## Compiled Tables Inventory (50 JSON files → 38 typed tables)

### Priority Group 1 — Static World Catalogues (24 JSON files)

| Root Field | Source JSON File(s) | Step 4B Server Module(s) |
|---|---|---|
| `npc_catalogue` | `monsters/templates.json`, `monsters/by_map.json`, `monsters/population_by_map.json` | `server/src/world/npc_catalogue.rs` |
| `quest_target_spawns` | `monsters/quest_target_spawns.json` | `server/src/world/quest_target_spawns.rs` |
| `loot` | `monsters/source_drops.json` | `server/src/loot.rs` |
| `death_scripts` | `monsters/source_death_scripts.json` | `server/src/death_scripts.rs` |
| `shops` | `items/shops.json` | `server/src/shop.rs` |
| `shop_changes` | `items/shop_changes.json` | `server/src/shop/changes.rs` |
| `crafting` | `items/crafting.json` | `server/src/crafting.rs` |
| `recipe_fixes` | `items/recipe_fixes.json` | `server/src/crafting/recipe_fixes.rs` |
| `enhancement_rules` | `items/enhancement_rules.json` | `server/src/crafting/enhancement_rules.rs` |
| `item_extensions` | `items/extension_items.json` | `server/src/item_extensions.rs` |
| `potion_scaling` | `items/potion_scaling.json` | `server/src/potion_scaling.rs` |
| `mounts` | `items/mounts.json` (gameplay + render layers) | `server/src/mounts.rs`, `server/src/mount_render.rs` |
| `pets` | `pets/catalogue.json` | `server/src/pets.rs` |
| `summons` | `summons/catalogue.json` | `server/src/summons.rs` |
| `gathering` | `gathering/catalogue.json`, `gathering/peeling.json` | `server/src/gathering.rs` |
| `herb_additions` | `gathering/herb_additions.json` | `server/src/gathering/herb_additions.rs` |
| `flowers` | `social/flowers.json` | `server/src/flowers.rs` |
| `teleport` | `maps/interactions/catalogue.json` | `server/src/teleport.rs` |
| `obstacles` | `maps/obstacles/catalogue.json` | `server/src/passability.rs`, `server/src/passability/client_obstacles.rs` |
| `client_traps` | `maps/client_traps/catalogue.json` | `server/src/passability/client_traps.rs` |
| `actor_sprites` | `sprites/actor_sprites.json` | `server/src/snapshot/sprite_catalogue.rs` |

### Priority Group 2 — Static Declarative Gameplay Rules (26 JSON files)

| Root Field | Source JSON File(s) | Step 4B Server / Shared Module(s) |
|---|---|---|
| `pk_rules` | `social/pk.json` | `server/src/social.rs` |
| `default_quick_bar` | `skills/default_quick_bar.json` | `server/src/default_quick_bar.rs` |
| `tower` | `dungeons/tower.json` | `server/src/dungeon.rs` |
| `trials` | `dungeons/trials.json` | `server/src/pet_mount/declaration.rs` |
| `pet_mount_progression` | `items/pet_mount_progression.json` | `server/src/pet_mount/declaration.rs` |
| `equipment_lines` | `items/equipment_lines.json` | `server/src/equipment_lines/declaration.rs` |
| `equipment_inlay` | `items/equipment_inlay.json` | `server/src/equipment_progression/inlay_declaration.rs` |
| `equipment_recycle` | `items/equipment_recycle.json` | `server/src/equipment_progression/recycle_declaration.rs` |
| `equipment_refine` | `items/equipment_refine.json` | `server/src/equipment_progression/refine_declaration.rs` |
| `activity_tasks` | `afk/activity_tasks.json` | `server/src/afk/declaration.rs` |
| `daily_commissions` | `afk/daily_commissions.json` | `server/src/afk/daily_declaration.rs` |
| `weekly_season` | `goals/weekly_season.json` | `server/src/goals/declaration.rs` |
| `achievements` | `goals/achievements.json` | `server/src/goals/declaration.rs` |
| `event_calendar` | `operations/event_calendar.json` | `server/src/operations/calendar.rs` |
| `old_player_gifts` | `operations/old_player_gifts.json` | `server/src/gift_codes/rules.rs` |
| `holiday_gifts` | `operations/holiday_gifts.json` | `server/src/holiday_gifts/rules.rs` |
| `v3.*` (10 sub-tables) | `v3/{economy,economy_cycle,map_policy,dynamic_rates,equipment_rules,world_bosses,pets_gacha,dungeons_dailies,titles,team}.json` | `shared/src/v3/config.rs`, `server/src/v3_config.rs` (plus string-literal doc/path refs in `gold.rs`, `starter_pack/open.rs`, `shared/src/v3/equipment.rs`, `shared/src/v3/pets_gacha.rs`) |

## Out of Scope (Kept as JSON by Design)

- Live-reloaded ops files via `live_file`: `assistant/sight.rs`, `couple_rules.rs`, `feedback/rules.rs`, `item_ledger/rules.rs`, `login_addresses.rs`, `pet_rules.rs`, `quest_ring.rs`, `storage_snapshot/rules.rs`, `trading.rs`, `travel_scrolls/mod.rs`, `workers/rules.rs`.
- SQLite durable save / admin records: `db.rs`, `db/local_sqlite.rs`, `db/admin_log.rs`, `session.rs`, `v3_store.rs`.
- Task IR subsystem (`data/tasks/scripts.fbs`): owned by Step 3.

## Step 4B Wiring Summary (Completed)

1. Generated `world_tables_generated.rs` in `server/crates/shared/build.rs` via `build_support/flatc.rs::generate_schema(..., "world_tables.fbs")`, exposed through `xlqy3_shared::world_tables_fb` (`verify_world_tables` checks `bytes.len() >= 8`, `"XWT1"` identifier, `flatbuffers::root_with_opts` with `max_tables: 2_000_000, max_depth: 64`, and `schema_version == 1`).
2. Decoded all 10 `data/v3/*.json` tables zero-JSON in `xlqy3_shared::v3::world_tables_decode*` (verified field-for-field against `data/v3/*.json` in `world_tables_fbs_matches_json_v3_bundle_field_for_field`).
3. Added pure in-memory (`&[u8]`, zero `std::fs`, zero locks) decoders under `server/crates/server/src/world_tables_fbs/` (each module <= 325 lines) and wired all 50 static world catalogues & declarative rule files to load zero-JSON from `data/world_tables.fbs`.
   - `PopulationSpawnRecord` reconstructs `spawn_id` when `spawn_id_override_idx == 0` as `format!("npc-spawn/population/{map}/{name}/{:04}", rec.source_slot())`.
   - `passability/client_obstacles.rs` and `passability/client_traps.rs` verify `obstacles.source_fnv1a64()` / `client_traps.source_fnv1a64()` against `EXPECTED_CATALOGUE_FNV1A64`.
   - Android offline packaging (`mobile/scripts/prepare-godot-android.sh`) archives the entire `data/` directory into `xlqy-offline-data.tgz`, automatically including `data/world_tables.fbs`.
4. Slashed `server/crates/server/tests/runtime_json_ratchet.rs`:
   - Reviewed JSON modules: **72 → 27 files** (**45 modules eliminated**, 0 remaining in `shared/src/v3/`).
   - Production JSON occurrences ceiling: **253 → 93** (**-160 occurrences**).
   - Added permanent ratchet `production_static_world_tables_are_flatbuffers_only` asserting zero production JSON occurrences across all migrated modules and valid `"XWT1"` header in `data/world_tables.fbs`.
