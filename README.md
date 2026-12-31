# xlqy-game — 仙侣奇缘2 Open-Source Rewrite

A full-stack, cross-platform Rust + WebAssembly rewrite of the classic 2D MMORPG **仙侣奇缘2 (XLQY2)**.

It includes an authoritative Rust game server, a Bevy/WASM graphical client (playable in the browser or packaged as a standalone Electron desktop app with built-in single-player/online switching), a lightweight mobile-first React + WASM web companion, a Tauri 2 auto-updating launcher, a cryptographically signed distribution toolchain, and pure-Rust FlatBuffers codegen via [`Shuozeli/flatbuffers-rs`](https://github.com/Shuozeli/flatbuffers-rs) (`flatc-rs-compiler`).

> **Assets note:** This public repository contains the engine, game logic, FlatBuffers schemas, build tools, documentation, and typed runtime declarations (`data/`). Original copyrighted art, sprite sheets, maps, and audio (`assets/`) are **not** included in this repository.

> **Play it:** [play.koevol.com](https://play.koevol.com) in the browser, or the desktop app from [xlqy.koevol.com](https://xlqy.koevol.com)

> **The story:** [I rewrote a 22-year-old Borland C++ MMO in Rust and WebAssembly for the browser](docs/blog/README.md) · [中文版](docs/blog/README.zh-CN.md)

## Architecture Documentation

Start here to understand how the pieces fit together:

- **[Architecture Overview](docs/architecture/README.md)** — High-level system diagram, component responsibilities, and core invariants (authoritative server, binary FlatBuffers-only serving, asset boundary).
- **[Backend / Server Game Components](docs/architecture/server-game-components.md)** — Authoritative boot/tick flow, complete server gameplay module catalog (combat/PvP, Task IR, assistant, equipment progression, AFK/rewards, social), and a "where to edit" backend reference.
- **[Client Game Components](docs/architecture/client-game-components.md)** — Client frame pipeline and component catalog across `client/crates/{core,app,web-facade}`, Bevy `client/src/` (input, `movement_sync`, `game_render`, `screen_ui`, `music`), and `web-companion/`, plus a "where to edit" client reference.
- **[Authoritative Server (`server/`)](docs/architecture/server.md)** — Workspace crates, runtime modes, and persistence infrastructure.
- **[Client & Web Companion (`client/`, `web-companion/`)](docs/architecture/client-and-web.md)** — Shared `core`/`app`/`wire`/`web-facade` crates, Bevy/WASM renderer, on-demand asset streaming, i18n pipeline, and the Mantine mobile companion.
- **[Wire Protocol & Data (`schema/`, `data/`)](docs/architecture/protocol-and-data.md)** — Binary WebSocket framing, FlatBuffers codegen (`flatc-rs-compiler`), the strict no-JSON-serving contract, and `data/` vs. `assets/`.
- **[Desktop, Launcher & Distribution (`desktop/electron/`, `launcher/`, `dist/`)](docs/architecture/desktop-and-distribution.md)** — Electron desktop shell, Tauri 2 updater/setup launcher, Ed25519-signed manifests/channels, content-addressed blob updates, and offline bundles.
- **[Testing & Verification](docs/architecture/testing-and-verification.md)** — `test-world`, declarative semantic tests, browser E2E, and parity/ratchet guards.
- **[Operations: Player Monitoring](docs/architecture/operations.md)** — The game server's `[act]` operator log and the read-only player dashboard (`ops/player-dashboard/`): live presence, 日志 history, and their privacy boundaries (chat is never logged).
- **[Self-Hosting & Deployment Guide](docs/deployment.md)** — Running your own server, web client, website, and distribution CDN with [`ops/deploy.env.example`](ops/deploy.env.example).

## Repository Layout

| Path | Description |
|---|---|
| `server/` | Authoritative Rust (`axum` + `tokio`) game server, map/catalogue compilers, `test-world` fixtures, and E2E crates. |
| `client/` | Bevy → WASM graphical game client plus reusable Rust crates (`core`, `app`, `wire`, `web-facade`, `testkit`). |
| `web-companion/` | Lightweight mobile/browser text companion UI (React + TypeScript + Mantine) powered by `client/crates/web-facade` compiled to WASM. |
| `desktop/electron/` | Desktop app shell (Electron) bundling the Bevy/WASM client and local server for offline solo play or online multiplayer. |
| `launcher/` | Tauri 2 desktop launcher & Setup installer with Ed25519-verified differential updates, tiered mirrors, and offline bundle support. |
| `dist/` | Release packaging & signing CLI (`xlqy-dist`) for content-addressed blobs, FlatBuffers manifests, channel pointers, and static CDN assembly. |
| `schema/` | FlatBuffers schemas (`schema/protocol/*.fbs`, `schema/map.fbs`, `schema/dist/dist.fbs`) shared by server, clients, launcher, and dist tools. |
| `build_support/` | Shared Cargo build-script helpers (`flatc-rs-compiler` from [`Shuozeli/flatbuffers-rs`](https://github.com/Shuozeli/flatbuffers-rs) and compile-time i18n catalogs). |
| `data/` | Typed game declarations and runtime data (items, monsters, skills, maps/obstacles, tasks/IR, dialogues, i18n catalogs). |
| `site/` | Static marketing/download website generator (`site/build.py`, zero-JS/no-JSON output). |
| `tools/` | Asset packing, web-client bundling, i18n extraction/translation, and parity-audit scripts. |
| `docs/` | Architecture guides, feature design documents, and changelog. |
| `ops/` | Operator tooling: the configuration template (`deploy.env.example`) and the player monitoring dashboard (`player-dashboard/`: Rust + React/Mantine, FlatBuffers over a WebSocket) and the alert relay (`alert-relay/`: the server's key numbers as OpenTelemetry metrics). |

## Prerequisites

- **Rust toolchain** (stable) + `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`)
- **Trunk** (`cargo install trunk`) for building the Bevy WASM client
- **Node.js 20+** and **pnpm** for `desktop/electron/` and `web-companion/`
- **Python 3.11+** (or `uv`) for build/site/tooling scripts

> No external `flatc` or `protoc` binary is needed — Cargo build scripts compile schemas automatically via `flatc-rs-compiler` from [`Shuozeli/flatbuffers-rs`](https://github.com/Shuozeli/flatbuffers-rs).

## Quick Start

### 1. Build and run the game server

```bash
# Build and start the server. Accounts and saves live in one SQLite file named
# by --storage-url (or XLQY_STORAGE_URL); the path must be absolute. This one is
# a throwaway file in a temp directory: pick a lasting path to keep the saves.
cd server
cargo run --release -p xlqy3-server --bin server -- --desktop-local \
  --storage-url "sqlite:$(mktemp -d)/save.sqlite3"
```

### 2. Build and test the shared client crates (no `assets/` required)

```bash
cd client
cargo test --release --workspace --exclude xlqy-bevy
```

### 3. Build the Web Companion (lightweight browser client, no `assets/` required)

```bash
cd web-companion
pnpm install
pnpm run check
pnpm run build
```

### 4. Build the graphical Bevy WASM client *(requires supplying `assets/`)*

```bash
cd client
trunk build --release
```

### 5. Package the Electron desktop app *(optional, requires `assets/`)*

```bash
# Build path-remapped release server and desktop WASM bundle
sh desktop/electron/build_release_server.sh /tmp/xlqy-release-target
(cd client && trunk build --release --dist dist-desktop)

# Package Electron shell
cd desktop/electron
pnpm install
node package.js \
  --server /tmp/xlqy-release-target/server/release/server \
  --client ../../client/dist-desktop \
  --out ./out
```

### 6. Run tests

```bash
# Server unit & integration tests
(cd server && cargo test --release -p xlqy3-server --lib)

# Client logic & wire tests (no assets/ required)
(cd client && cargo test --release --workspace --exclude xlqy-bevy)

# Distribution & launcher core tests
(cd dist && cargo test --release)
(cd launcher && cargo test --release -p xlqy-launcher-core)

# Electron shell unit tests
(cd desktop/electron && node --test *.test.js)

# Web companion (WASM facade + TypeScript + Vitest)
(cd web-companion && pnpm run check && pnpm run build)
```

## Core Project Rules

- **No JSON serving ([`AGENTS.md`](AGENTS.md)):** Production network and static asset boundaries never serve JSON. All structured gameplay and distribution traffic uses binary FlatBuffers; JSON is restricted to build inputs, declarations, and versioned durable storage.
- **Self-contained runtime root:** Runtime code never depends on files outside this directory.

## License

Licensed under the [MIT License](LICENSE).
