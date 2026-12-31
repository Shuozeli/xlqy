# 2026-12-18: Concurrent Login Argon2id OOM & 1,000-Bot Headless WASM Docker Load Test

## 1. Summary

While building a 1,000-account headless WASM (`xlqy-web-facade`) load test against a production-spec local Docker container (`--memory=2g --cpus=2`, default system allocator), the first 1,000-bot run uncovered a critical DoS/OOM vulnerability:

- **Before fix**: ~400 concurrent logins spawned **413 OS threads** (`tokio::task::spawn_blocking`) running **Argon2id** (~19 MiB per concurrent hash) simultaneously, spiking container memory from `379 MiB` to `1.904 GiB / 2 GiB (95.18%)` in 5 seconds and triggering an immediate **`OOMKilled=true (ExitCode=137)`** at `t=6s`.
- **Fix**: Added bounded concurrency semaphores in `server/crates/server/src/runtime.rs`:
  - `auth_blocking` (`MAX_CONCURRENT_AUTH_HASHES = 4`): gates `db::register_account` and `db::verify_account` (`session.rs`), capping peak Argon2id memory to ~76 MiB regardless of login burst size.
  - `storage_blocking` (`MAX_CONCURRENT_STORAGE_BLOCKING = 16`): caps all other SQLite blocking calls so reconnect bursts cannot spawn hundreds of OS threads.
  - Added unit test `runtime::debug_clock_tests::auth_blocking_caps_concurrent_password_hashes`.

## 2. Reusable Load Test Suite

Added under `tools/loadtest/`:
- `tools/loadtest/wasm_worker.mjs`: Node.js `worker_threads` worker loading the real compiled `xlqy-web-facade` WebAssembly module (`web-companion/src/generated/facade/xlqy_web_facade_bg.wasm`) over native WebSocket (`ws://127.0.0.1:17003/ws`), supporting both `login-burst` and `combat` (login → create character → enter world → `assistant_start()`) modes.
- `tools/loadtest/run_loadtest.mjs`: Multi-worker orchestrator sampling bot progression, `docker stats`, and container `OOMKilled` status.
- `tools/loadtest/README.md`: Setup and usage instructions.

## 3. Verification Results (2 GiB RAM / 2 CPU Docker, Default Allocator)

| Test Scenario | Bots | Authed / Fighting | Closed / Err | Peak PIDs (Steady) | Peak Mem (Steady) | Steady CPU | `peak_hold_us` | Container |
| --- | ---: | ---: | ---: | ---: | --- | ---: | ---: | --- |
| **Login Burst (Before Fix)** | 1,000 | 0 / 0 | 1,000 / 1,000 | 413 | 1.904 GiB → OOM | 194.7% | — | **OOMKilled (137)** |
| **Login Burst (After Fix)** | 1,000 | **1,000** / 0 | **0 / 0** | 11 (4) | 749.1 MiB (**673 MiB**) | 1.3% | — | **Running (0 OOM)** |
| **Full Combat (100 bots)** | 100 | 100 / **100** | **0 / 0** | 12 (4) | 665.1 MiB (**595.3 MiB**) | 29–34% | — | **Running (0 OOM)** |
| **Full Combat (500 bots)** | 500 | 500 / **500** | **0 / 0** | 13 (4–5) | 1.042 GiB (**900.7 MiB**) | 73–80% | 74.9 ms | **Running (0 OOM)** |
| **Full Combat (1,000 bots)** | 1,000 | 1,000 / **1,000** | **0 / 0** | 14 (**4**) | 2.000 GiB (**1.648 GiB**) | **114%** | 75.3 ms | **Running (0 OOM)** |

### Key Takeaways
1. **Login burst OOM is eliminated**: 1,000 simultaneous Argon2id logins complete in ~28 seconds with `0` disconnects, `pids <= 11`, and peak RAM `749 MiB` (36.6% of 2 GiB).
2. **1,000 concurrent headless WASM combat bots fit inside 2 GiB / 2 CPU**: All 1,000 bots logged in, created characters, entered the world, and fought with `0` disconnects, steady-state RAM flat at `1.648 GiB (82.4%)`, steady-state CPU at `114%` (out of 200%), `pids = 4`, and `peak_hold_us = 75.3 ms`.
3. **Next bottleneck to watch**: At 500–1,000 bots on a single map, `world` lock leases reach `2.6M–4.1M / min` (`peak_wait_us = 95–281 ms`), which is the natural next scaling frontier if single-map concurrency ever needs to exceed 1,000 bots.
