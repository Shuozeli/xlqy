# Contributing to xlqy2

Contributions, bug reports, and documentation improvements are welcome!

## Core Repository Rules

1. **No JSON serving ([`AGENTS.md`](AGENTS.md)):** Production network endpoints (`/ws`, HTTP routes) and static web/distribution trees must never serve JSON. Structured wire traffic uses binary FlatBuffers defined in `schema/`.
2. **No copyrighted assets:** Do not commit original game art, sprite sheets, map images, or audio (`assets/`). Runtime gameplay declarations and numeric metadata belong in `data/`.
3. **No secrets or personal infrastructure:** Never commit API keys, passwords, private keys, personal hostnames, or internal server IPs. Operator configuration belongs outside git (see [`ops/deploy.env.example`](ops/deploy.env.example)).

## Building & Testing Without `assets/`

All of the following build and pass tests cleanly on a fresh clone without `assets/`:

```bash
# 1. Authoritative server
(cd server && cargo test --release -p xlqy3-server --lib)

# 2. Shared client Rust crates (wire, core, app, web-facade, testkit)
(cd client && cargo test --release --workspace --exclude xlqy-bevy)

# 3. Distribution toolchain & Tauri launcher core
(cd dist && cargo test --release)
(cd launcher && cargo test --release -p xlqy-launcher-core)

# 4. Electron desktop shell
(cd desktop/electron && node --test *.test.js)

# 5. Web Companion (React + WASM facade)
(cd web-companion && pnpm install && pnpm run check && pnpm run build)
```

> Building the full graphical Bevy/WASM client (`client/` / `xlqy-bevy`) additionally requires supplying your own `assets/` package.
