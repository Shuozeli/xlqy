# Server Refactor Journal (`xlqy3-server`)

> Living engineering log for incrementally refactoring `server/crates/server` toward clear ownership boundaries, zero unnecessary global `world.lease()` churn, bounded queues, and readable modules.

## Baseline (2026-12-18, after PR #220 `98ea7d6`)
- `server/crates/server/src/session.rs`: **27,636 lines**
- `server/crates/server/src/world.rs`: **14,699 lines**
- Production `world` leases/min (5–6 active players): **~121k – 166k / min** (~2,000–2,700 leases/sec)
- Production steady-state memory: `VmRSS ~455 MB` (`RssAnon ~428 MB`, 92 maps / 66,924 eagerly spawned entities)
- Mailboxes (`world/mailboxes.rs`): `map_events` bounded (`512`); remaining 7 lanes still `mpsc::unbounded_channel`.

## Target Architecture Guardrails
1. **Session-local state never leases `World`**: `SessionLoopHooks::before_event` must do **0** `world.lease()` calls on idle/unchanged turns.
2. **No unbounded queues on hot paths**: All per-session delivery lanes have explicit bounds and backpressure behavior.
3. **Observable world state**: `world owner stats` reports collection sizes (`maps`, `online`, `npcs`, `floor_items`, `instances`) alongside tick/lease timings.
4. **Incremental extraction**: Every refactor step lands as a small, green, reviewable PR without breaking gameplay parity.

---

## Log

### 2026-12-18 — Phase 1: Observability + Bounded Mailbox Guardrails
- **Branch**: `refactor/server-phase1-leases-and-guards`
- **Completed**:
  1. Added non-blocking (`try_lease()`) collection-size telemetry (`maps`, `online`, `npcs`, `floor_items`, `instances`, `npc_routes`) to the periodic `world owner stats` log in `server/crates/server/src/world.rs`.
  2. Added regression guardrail test `bounded_map_events_lane_refuses_overflow_without_unbounded_growth` in `server/crates/server/src/world/mailboxes.rs`.
  3. Audited `SessionLoopHooks::before_event`: confirmed `flush_pending_grants` and `jump::expire_overdue` already fast-path skip `world.lease()`; the only remaining per-turn `world.lease()` in `before_event` is `source_receipt_context::refresh`.
- **Verified**: `cargo test --lib world::mailboxes` (7/7 passed), `cargo test --lib session::source_receipt_context` (4/4 passed).
### 2026-12-18 — Phase 2 (Goal 1): Zero Per-Turn `world.lease()` in `SessionLoopHooks::before_event`
- **Branch**: `refactor/server-phase2-zero-before-event-leases`
- **Completed**:
  1. Wrapped `World::assistant_runtimes` in `AssistantRuntimes` (`Deref<Target = HashMap<...>>`) in `server/crates/server/src/session/source_receipt_context/mod.rs`, automatically bumping an atomic `ASSISTANT_CONTEXT_EPOCH` on every mutation (`insert`, `remove`, `get_mut`, `entry`, `rekey`).
  2. Updated `SessionLoopHooks::before_event` to check `current_epoch()` and `item_lock` before calling `source_receipt_context::refresh(world, player)`. On steady-state turns, `before_event()` now performs **0** `world.lease()` calls.
- **Verified**: `session::source_receipt_context` (4/4), `session::loop_hooks` (3/3), and 16-bot `assistant_crowd_soak_e2e` (30 s, 215 hits, 274 casts, `longest_silence <= 1.03 s`) all passed.

### 2026-12-18 — Phase 3 (Goal 2): All Mailbox Lanes Bounded + Structural No-Unbounded Guardrail
- **Branch**: `refactor/server-phase3-bounded-mailboxes`
- **Completed**:
  1. Converted all 8 per-character mailbox lanes (`npc_hits`, `combat`, `gold_updates`, `remote_recall`, `friend_list`, `messages`, `storage`, `map_events`) in `server/crates/server/src/world/mailboxes.rs` from `mpsc::unbounded_channel` to bounded `mpsc::channel(LANE_CAPACITY)` (`LANE_CAPACITY = 512`) with non-blocking `try_send`.
  2. Added structural guardrail test `mailboxes_module_never_uses_unbounded_channels` so no unbounded channel can be reintroduced into `world/mailboxes.rs`.
- **Verified**: `world::mailboxes` (8/8), `session::channel_order_tests` (1/1), and 16-bot `assistant_crowd_soak_e2e` (30 s, 205 hits, 273 casts) all passed.

### 2026-12-18 — Phase 4 (Goal 3): Extract `world.rs` Tests & Enforce Server Module Size Ratchet
- **Branch**: `refactor/server-phase4-module-ratchet-and-splits`
- **Completed**:
  1. Extracted the 6,278-line inline `#[cfg(test)] mod tests` block from `server/crates/server/src/world.rs` into `server/crates/server/src/world/tests/mod.rs`, reducing `world.rs` from **14,721 → 8,444 lines (-43%)**.
  2. Added `server/crates/server/tests/module_size_ratchet.rs` enforcing CI line-count ceilings on `src/world.rs` (≤ 9,000) and `src/session.rs` (≤ 27,640) as well as the bounded-mailbox invariant.
- **Verified**: `module_size_ratchet` (2/2), `world::mailboxes` (8/8), and `session::channel_order_tests` (1/1) all passed.

- **Next (Phase 5 / Goal 4)**:
  1. Implement lazy public-map activation / idle eviction so empty public maps do not hold 66,924 entities in RAM at startup, and verify baseline RSS reduction locally.

### 2026-12-18 — Phase 5: Lazy Public-Map Activation & Idle Eviction (Goal 4)
- **Branch / PR**: `refactor/server-phase5-lazy-maps`
- **Changes**:
  - Added `populated: bool` and `empty_since: Option<Instant>` to `MapInstance` (`server/crates/server/src/world.rs`).
  - Added `load_maps_lazy` (used by `runtime.rs` at production startup) which registers all 92 lightweight `MapInstance` shells with `populated = false` and stores `SourceMapNpcCatalogue` blueprints without spawning 66,924 idle NPCs.
  - Added `World::ensure_map_populated(&mut self, map_id)` and wired it into all 10 map-entry / `.subscribe()` sites (`ws.rs`, `session.rs`, `session/instance.rs`, `session/pvp.rs`, `session/assistant_scenarios/driver.rs`) plus a belt-and-suspenders check in `decision_tick_in`.
  - Added `World::evict_idle_public_maps(&mut self, now)` in the 1 Hz `decision_tick_in` loop: after `PUBLIC_MAP_IDLE_EVICT_SECS = 300` s with 0 online players and no active boss respawn timers (`BossKind != NotBoss && relive_timer > 0`), clears and shrinks `npcs`, `npc_routes`, `owned_follow`, `kill_settlement_wait_secs`, and `floor_items`, resetting `populated = false`. Private dungeon instances (`@`) are untouched.
  - Updated `afk::WorldSpawns` (`server/crates/server/src/afk/mod.rs`) to validate daily declarations against lazy map blueprints via a short-lived local cache dropped immediately after `afk::load`.
- **Measurements & Verification**:
  - Local 0-player `server` baseline RSS (macOS debug build, default system allocator): **472.2 MB → 439.4 MB** (`-32.8 MB`, 0 spawned NPCs at startup instead of 66,924). Note: this empirically proves that the remaining ~439 MB baseline RSS is static startup catalogues / 92 obstacle & trap grids rather than spawned NPC instances (a clear next target if further static-memory reduction is desired).
  - Unit tests: `world::tests::lazy_public_maps_start_unpopulated_and_populate_on_demand` (ok), `world::tests::idle_public_map_eviction_respects_timeout_players_and_boss_timers` (ok), `module_size_ratchet` (2/2 ok).
  - 16-bot 30s soak test (`XLQY_CROWD_BOTS=16 XLQY_CROWD_SECONDS=30 cargo test --features test-world-harness --test assistant_crowd_soak_e2e every_assistant_on_a_crowded_map_keeps_fighting -- --ignored --nocapture`): passed (216 hits, 280 casts, `longest_silence <= 1.016s`).
- **Status**: All 4 refactoring goals complete and verified without changing the memory allocator.

### 2026-12-18 — Phase 6: Login Argon2id Concurrency Cap & 1,000-Bot Headless WASM Load Test
- **Branch / PR**: `fix/login-argon2-concurrency-and-loadtest`
- **Changes**:
  - Added `auth_blocking` (`MAX_CONCURRENT_AUTH_HASHES = 4`) and bounded `storage_blocking` (`MAX_CONCURRENT_STORAGE_BLOCKING = 16`) in `server/crates/server/src/runtime.rs`, routing `db::register_account` and `db::verify_account` through `auth_blocking`.
  - Added reusable headless WASM + Docker load-test suite in `tools/loadtest/` (`wasm_worker.mjs`, `run_loadtest.mjs`, `README.md`) supporting `login-burst` and `combat` modes.
  - Documented full root cause and 100 / 500 / 1,000-bot results in `docs/postmortems/2026-12-18-login-argon2-oom-and-wasm-loadtest.md`.
- **Verification**:
  - `runtime::debug_clock_tests::auth_blocking_caps_concurrent_password_hashes` (ok), `module_size_ratchet` (2/2 ok).
  - 2G / 2CPU Docker stress tests: 1,000-account `login-burst` (`1000/1000 authed`, `pids <= 11`, `749 MiB` peak, `0 OOM`), and 1,000-account `combat` (`1000/1000 fighting`, `0` disconnects, `1.648 GiB` steady RAM, `114%` CPU, `pids = 4`, `0 OOM`).
