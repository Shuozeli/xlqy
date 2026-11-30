# 仙侣奇缘2 网页版 (web client)

The normal game client as a mobile-first web page (React 19 + Mantine 9). Shared game logic
(session, wire, world state, projections) is the Rust crate `client/crates/web-facade`, compiled
to WebAssembly; this package only renders the facade's projections and pipes WebSocket bytes.
Design: [docs/web-companion/](../docs/web-companion/README.md).

```
src/generated/facade/   wasm-bindgen output (pnpm run wasm; gitignored) — the TS contract
src/app/                GameDriver (pumps the facade), FacadePort, *_model (plain snapshots), LinkMonitor
src/platform/           SocketPipe (binary WebSocket, text frames refused), 记住账号 storage
src/ui/store/           DriverProvider + useSnapshot/useLink (the only React↔game bridge)
src/ui/                 shell/ (status bar, tabs), login/, characters/, character/, items/,
                        navigation/, social/, assistant/, chat/, overlays/, feedback/, icon/
src/styles/             mantine.css (per-component Mantine CSS), app.css (layout)
scripts/                build-wasm, bundle-budget, copy-icons/maps, no-JSON gate, CSP, dev server,
                        browser smokes (smoke-lib.sh), cdp-mobile-shot
```

## Commands (pnpm only)

```bash
pnpm install
pnpm run check     # WASM build + size budget, typecheck, lint, vitest
pnpm run build     # dist/: page, facade .wasm, icons, nav/ map files, _headers; JS/CSS gzip budget; no-JSON gate
pnpm run dev       # Vite bound to the Tailscale IP; prints the MagicDNS URL
```

`pnpm run wasm` needs the `wasm32-unknown-unknown` target and `wasm-bindgen` CLI 0.2.127
(PATH, `WASM_BINDGEN`, or trunk's cache); `wasm-opt` is used when available.

## Browser smoke

Run a local server bound to the Tailscale IP with a seeded smoke-only account, build with
`VITE_XLQY_WS_URL`, serve `dist/` through `serve-lib`, then:

```bash
SMOKE_ACCOUNT=… SMOKE_PASSWORD=… scripts/browser-smoke.sh "http://$TAILSCALE_HOST:<port>/"
```

Step-by-step: [codelabs.md, Codelab 1](../docs/web-companion/codelabs.md).
