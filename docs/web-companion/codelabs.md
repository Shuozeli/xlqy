# XLQY Web Client (网页端) — Codelabs

## Codelab 1 — Run the web client against a local server

1. Addressing (servers bind to the Tailscale IP; URLs use MagicDNS):
   ```bash
   export TAILSCALE_IP=$(tailscale ip -4)
   export TAILSCALE_HOST=$(tailscale status --json | jq -r '.Self.DNSName' | sed 's/\.$//')
   ```
2. A throwaway SQLite file in a temp directory and a seeded smoke world (never real
   accounts). The seed example opens the file through the server's own storage code, which
   creates the schema:
   ```bash
   export XLQY_SMOKE_DIR="$(mktemp -d)"
   export XLQY_STORAGE_URL="sqlite:$XLQY_SMOKE_DIR/save.sqlite3"
   cd server
   cargo run --features test-world-harness -p xlqy3-server --example seed_test_world -- \
     ../data crates/test-world/tests/fixtures/social-two-nearby.world.json "$XLQY_SMOKE_DIR/prov.json" \
     "$XLQY_STORAGE_URL" web-smoke-pass local-smoke
   ```
3. Start the server bound to the Tailscale IP, allowing the page origin, on that file:
   ```bash
   XLQY_WEB_ORIGINS="http://$TAILSCALE_HOST:9447" ./target/debug/server \
     --ws-plain-bind $TAILSCALE_IP:7391 --data ../data \
     --storage-url "$XLQY_STORAGE_URL"
   ```
4. Build the page against it and serve `dist/` with `serve-lib`:
   ```bash
   cd web-companion
   pnpm run wasm
   VITE_XLQY_WS_URL="ws://$TAILSCALE_HOST:7391/ws" pnpm exec vite build
   node scripts/bundle-budget.mjs dist && node scripts/copy-icons.mjs dist && node scripts/copy-maps.mjs dist && node scripts/no-json-gate.mjs dist
   serve-lib register --route / --port 9447 --bind $TAILSCALE_IP "$PWD/dist"
   curl -I "http://$TAILSCALE_HOST:9447/"
   ```
5. Smoke through the dedicated CDP Chrome:
   ```bash
   SMOKE_ACCOUNT=browser-social-account-b SMOKE_PASSWORD=web-smoke-pass \
     scripts/browser-smoke.sh "http://$TAILSCALE_HOST:9447/"
   ```
   Two tabs (team invite/accept + cross-map 前往 through the portal table; seed a copy of the
   fixture with 社交乙 near the 杭州城→天目山 portal, e.g. `{"map":"杭州城","x":600,"y":330}`):
   ```bash
   SMOKE_A_ACCOUNT=browser-social-account-a SMOKE_A_PASSWORD=web-smoke-pass \
   SMOKE_B_ACCOUNT=browser-social-account-b SMOKE_B_PASSWORD=web-smoke-pass SMOKE_B_CHARACTER=社交乙 \
     scripts/browser-social-smoke.sh "http://$TAILSCALE_HOST:9447/" "$(mktemp -d)"
   ```
   注册 + 创建角色 (a new account name each run):
   ```bash
   SMOKE_ACCOUNT=webreact03 SMOKE_PASSWORD=web-smoke-pass SMOKE_CHARACTER=网页新秀 \
     scripts/browser-register-smoke.sh "http://$TAILSCALE_HOST:9447/"
   ```
   日志 (开始/停止挂机 → entries newest first, chips, page still scrolls):
   ```bash
   SMOKE_ACCOUNT=browser-social-account-b SMOKE_PASSWORD=web-smoke-pass \
     scripts/browser-log-smoke.sh "http://$TAILSCALE_HOST:9447/"
   ```
   NPC 任务标志 (a fresh Lv1 character from the 注册 smoke: 新手指导员 `!`, 禄星 `?`):
   ```bash
   SMOKE_ACCOUNT=webreact03 SMOKE_PASSWORD=web-smoke-pass \
     scripts/browser-task-marks-smoke.sh "http://$TAILSCALE_HOST:9447/"
   ```
   Every smoke fails on a CSP violation (`<html data-csp-violations>`). Phone-size screenshot of the
   page in the CDP Chrome (loopback CDP; prints a layout check):
   ```bash
   node scripts/cdp-mobile-shot.mjs ":9447" /path/to/shot.png 375 812
   ```
6. Clean up: `serve-lib deregister --route / --port 9447 --bind $TAILSCALE_IP`, stop the
   server, `rm -rf "$XLQY_SMOKE_DIR"` (the save file with its `-wal`/`-shm`).

## Codelab 2 — Add a web action (e.g. 使用物品)

1. **Rust first.** Add `WebUiEvent::UseItem { slot }` in `client/crates/web-facade/src/client/event.rs`;
   in `model.rs` map it to the existing typed command and push
   `xlqy_wire::encode_client_command(&ClientCommand::…)` to the outbox. No new rules in the facade:
   if logic is missing, move it down into `core`/`app` from `client/src` first.
2. Test natively (Arrange-Act-Assert) in `client/tests.rs`: dispatch the event, decode the
   outgoing frame with the generated bindings, assert the command fields.
3. Expose it in `bindings/mod.rs` (`pub fn use_item(&mut self, slot: u32)`), run `pnpm run wasm`;
   the method appears in `src/generated/facade/xlqy_web_facade.d.ts`.
4. Add it to `FacadePort` and `GameDriver`; in React call it from a component through `useDriver()`
   (wrap consequential actions in `useDialogs().confirm(...)`), test the driver with `FakeFacade` and
   the component with `test/support/world.tsx` (`renderWorld`, Testing Library).

## Codelab 3 — Add a projection field

1. Add the field to the view struct in `projection/model.rs` (strings / bools / u32 only).
2. Fill it in `projection/sheet.rs` from `WorldSnapshot`; test in `projection/tests.rs` with a
   frame from `src/testing/frames.rs`.
3. Copy it in `web-companion/src/app/view_model.ts` (or the matching `*_model.ts`); render it from
   `useSnapshot()`.

## Codelab 4 — Server presence and takeover tests

```bash
cd server
cargo test -p xlqy3-shared --test client_kind_wire
RUST_MIN_STACK=16777216 cargo test -p xlqy3-server --lib -- takeover presence
# Each test stores its saves in its own temporary SQLite file; no database service.
RUST_MIN_STACK=16777216 \
  cargo test -p xlqy3-server --features test-world-harness --test production_e2e -- --ignored web_client
```
