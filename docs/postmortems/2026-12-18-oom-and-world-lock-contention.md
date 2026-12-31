# Postmortem & Fix Guide: Server OOM Kill and `world` Lock Contention (2026-12-18)

> Written for both `Shuozeli/xlqy` and any forked server repositories that share `server/crates/server` (`World`, `SessionLoopHooks`, `world::mailboxes`, `lock_watchdog`).

## 1. Incident Summary

On 2026-12-18 (after ~8.5 hours of uptime following a server deploy), the Linux OOM Killer terminated the `xlqy3-server` process at **1.15 GiB anon-RSS** on a **1.7 GiB RAM / 0 B Swap** host.
During the ~20 minutes leading up to the OOM kill:
- `world owner stats` recorded **260,000 – 358,702 `world` leases per minute (~4,300 – 6,000 leases/sec)** with only ~5–7 active players.
- `lock_watchdog` fired **96 warnings** (`world lock held for more than 2 s`, up to **4.7 s**), and `engine_host` recorded a **9.2 s** stall (`owner held its state too long owner=world what="lease" held_ms=9201`).
- `systemd` automatically restarted the service 3 seconds after the OOM kill; post-restart `lock_watchdog` warnings dropped back to **0**.

---

## 2. Local Reproduction & Live Evidence

### 2.1 Baseline Memory & Local 16-Bot Soak Test
Running the production soak harness locally (`XLQY_CROWD_BOTS=16 XLQY_CROWD_SECONDS=60 cargo test --features test-world-harness --test assistant_crowd_soak_e2e every_assistant_on_a_crowded_map_keeps_fighting -- --ignored --nocapture`) with RSS sampled every 4 seconds:
- **Startup peak**: `~892 MB` RSS (92 maps, 66,924 pre-spawned authoritative entities, 92 obstacle grids, 92 trap maps, and startup temporary allocations).
- **Steady-state after startup**: `~512.7 MB` RSS (macOS) / `~588–601 MB` anon-RSS (Linux).
- **During 16-bot crowded combat (60 s)**: `512.7 MB → 513.0 MB` (+0.3 MB total — **no per-tick combat leak**).

### 2.2 Live Memory Profile on Production
Inspecting `/proc/<pid>/status` and `/proc/<pid>/smaps` on the live Linux server after restart:
- `RssAnon` stabilized around **588–601 MB** (`0 KB` growth across quiet 4-minute windows), with discrete step jumps (e.g., **+13.4 MB** during rapid multi-floor 通天塔 clears + mail/reward grants).
- Of the `~588 MB` anon-RSS:
  - `[heap]`: `~377 MB`
  - 5 anonymous per-thread glibc malloc arenas: `~200 MB` (`45 + 42 + 38 + 38 + 37 MB`).

---

## 3. Root Causes (Code-Level — No Allocator Swap Required)

### Root Cause A: Excessive `world.lease()` Churn in `SessionLoopHooks::before_event`
In `server/crates/server/src/session/loop_hooks/mod.rs` (`SessionLoopHooks::before_event`), **every single session loop iteration** unconditionally acquires **3–5 separate `world` leases**:
1. `source_receipt_context::refresh(world, player).await` → acquires `world.lease()`.
2. `crate::rewards::session::flush_pending_grants(player, world).await` → acquires `world.lease()` even when there are no pending grants.
3. `crate::session::world_job::run(world, player, |_, player| self.log_watch.observe(player)).await` → acquires `world.lease()` **even though `log_watch.observe(player)` does not read or mutate `job_world` at all**.
4. `super::jump::expire_overdue(player, world, writer).await` → acquires `world.lease()` even when the player has no active jump.

**Impact**:
- Even 5–7 active players generate **170,000 – 358,702 `world` leases per minute (~2,800 – 6,000 leases/sec)**.
- Under that contention, `lock_watchdog` (`world.try_lease()` every 250 ms) fails 8+ consecutive probes and reports `world lock held > 2 s`, even when individual lease durations are 20–50 ms.
- High-frequency cross-thread allocation/free churn across Tokio worker threads causes glibc's per-thread arenas to retain ~200 MB+ of fragmented heap pages.

### Root Cause B: Unbounded `mpsc::unbounded_channel` Mailboxes Under Backpressure
In `server/crates/server/src/world/mailboxes.rs`, every per-character delivery lane (`map_events`, `npc_hits`, `combat`, `messages`, etc.) uses `tokio::sync::mpsc::unbounded_channel()`.
- When `world` lock contention or OS memory pressure stalls a session for 2–9 seconds on a crowded map, `World::deliver_map_events` continues fan-out posting `MapEventDelivery` clones into every online player's unbounded channel.
- Combined with the ~600 MB baseline and 0 B Swap on a 1.7 GiB host, a stall + burst spike pushes anon-RSS past 1.15 GiB and triggers the Linux OOM Killer.

### Root Cause C: High Baseline Memory Footprint on Startup (~600 MB Steady-State, ~890 MB Startup Peak)
Pre-spawning all 66,924 entities + loading all 92 obstacle/trap grids eagerly at startup leaves very little headroom on 2 GiB hosts without swap.

---

## 4. Long-Term Architectural Solution (For Both Main Repo and Fork)

Do **not** treat this with allocator swaps or swapfile band-aids. Fix the three structural causes directly:

### 4.1 Per-Map Ownership & Zero-Lease Session-Local State (Eliminate Global `world` Lock Contention)
- **Keep session-local state strictly local**: `log_watch`, `item_preparation`, `task_marks`, `speed_announcement`, and jump deadlines belong to the session owner. They must never call `world.lease()` or `world_job::run`.
- **Single batched world boundary per turn (immediate structural refactor)** → **Per-map actors (target architecture for the fork)**:
  - A session should never acquire 3–5 micro-leases per loop iteration; at most **one** batched world interaction when world-visible state actually changes.
  - In the forked architecture, **shard `World` by `map_id`** (one independent actor/owner per active map) plus a small lock-free/read-mostly global directory (`online`, `parties`, `guilds`, cross-map chat). Players fighting on Map A never contend with Map B or private dungeon instances.

### 4.2 Bounded Mailboxes with Coalescing & Resync-on-Overflow (Eliminate Unbounded Memory Growth)
Replace `mpsc::unbounded_channel` in `world/mailboxes.rs` with two explicit, bounded delivery classes per session:
- **Reliable control lane** (bounded, e.g. capacity `256`): trade, rewards, inventory/gold commits, system/chat messages. If a client cannot drain it within a grace window, **disconnect the stalled session cleanly** so it reconnects from durable state rather than growing server RAM.
- **Coalescing map-event lane** (bounded ring, e.g. capacity `128–256`): movement, HP/MP, and combat broadcasts. On overflow, **drop stale intermediate deltas and set `needs_map_resync = true`**; on the next drain, send one fresh visible-entity snapshot. Memory per session becomes strictly **$O(1)$** regardless of crowd density or client lag.

### 4.3 Lazy Map Activation + Compact Bitset Grids (Cut Baseline RAM from ~600 MB to <100 MB)
- **Lazy-load & idle-evict maps**: Do not eagerly spawn all 66,924 entities across all 92 maps at boot. Spawn a `MapInstance` only when the first player enters it, and evict empty public maps after an idle grace period (e.g. 5 minutes, preserving only long-cooldown boss timers).
- **Compact obstacle/trap grids**: Store passability/trap grids as compact bitsets (1 bit per cell) inside shared immutable `Arc<GameData>` rather than per-map mutable vectors.
- **Result**: With 5–20 players across 3–8 active maps, live entities drop from `66,924` to `~2,000–5,000`, cutting baseline RAM by **>80%** and world tick CPU by **~10×**.
