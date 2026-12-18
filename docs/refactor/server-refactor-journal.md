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
