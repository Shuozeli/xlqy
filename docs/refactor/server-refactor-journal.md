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
- **Next (Phase 2)**:
  1. Cache/push `assistant_running` + `assistant_stop_reason` into session state so `source_receipt_context::refresh` needs **0** `world.lease()` calls on steady-state turns.
  2. Begin splitting `session.rs` (27,636 lines) into cohesive submodules with a module-size ratchet test.
  3. Design and implement lazy public-map activation / idle eviction to cut baseline RAM from ~450–600 MB to <100 MB.
