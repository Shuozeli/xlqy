# XLQY Web Client (网页端)

The normal 仙侣奇缘2 game client as a **simple text web page**: same account and login as the
desktop client, the character is online in the world, all features (phased), no map or sprite
rendering. Shared game logic runs as WebAssembly; TypeScript only renders text.

**Status:** phase 1 built (2026-11-17): login (`client_kind=web`), character select, enter the
world, character sheet / equipment / bag / warehouse / friends, 「网页端在线」, takeover between
clients. The earlier "web companion" design is superseded (design §10).

| Doc | Content |
|---|---|
| [design.md](design.md) | Decisions, protocol, takeover, navigation, 挂机, screens, phased plan |
| [architecture.md](architecture.md) | Components, WASM facade boundary, what moves down, tests |
| [tasks.md](tasks.md) | Pending tasks by phase |
| [codelabs.md](codelabs.md) | Walkthroughs: run locally, add a facade event, test |
| [index.html](index.html) | Browser preview of these docs |

## At a glance

- **Page**: `web-companion/` — React 19 + Mantine 9 + Vite + TypeScript, **pnpm** (mobile-first; design W7).
- **Shared logic**: `client/crates/web-facade` (WASM) over `xlqy-core`, `xlqy-app`, `xlqy-wire`.
- **Server**: unchanged session model; `C2sLogin.client_kind`, presence `online_client`, takeover.
- **Wire**: binary FlatBuffers only; no JSON on any serving boundary (`AGENTS.md`).
- **Hosting**: `https://m.example.com` (Pages, phase 6); icons at `/icons/i/<id>.png`.

## Commands

```bash
cd web-companion
pnpm install
pnpm run check        # build WASM facade, typecheck, lint, vitest
pnpm run build        # dist/ (WASM, icons, no-JSON gate)
pnpm run dev          # Vite bound to the Tailscale IP (scripts/dev.mjs)
cd ../client && cargo test -p xlqy-web-facade
cd ../server && RUST_MIN_STACK=16777216 cargo test -p xlqy3-server --lib takeover
```
