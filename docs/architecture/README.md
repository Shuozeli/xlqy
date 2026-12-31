# XLQY Game Architecture Overview

This document is the architectural entry point for **xlqy-game**, a cross-platform Rust + WebAssembly rewrite of the 2D MMORPG *仙侣奇缘2 (XLQY2)*.

## High-Level System Architecture

```mermaid
flowchart TB
    subgraph Players["Player Surfaces"]
        Electron["Desktop App<br/>(Electron + Bevy WASM)"]
        WebFull["Full Web Client<br/>(Browser Bevy WASM)"]
        WebComp["Web Companion<br/>(React + Mantine + WASM Facade)"]
        Launcher["Tauri 2 Launcher / Setup<br/>(xlqy-launcher)"]
    end

    subgraph CoreClient["Shared Client Rust Crates (client/crates/*)"]
        Core["core<br/>(serde-free domain state & reducers)"]
        App["app<br/>(session state machine & commands)"]
        Wire["wire<br/>(FlatBuffers encode/decode)"]
        Facade["web-facade<br/>(wasm-bindgen bridge)"]
    end

    subgraph Runtime["Authoritative Game Server (server/)"]
        WS["Axum Binary WebSocket (/ws)"]
        World["World & Session Simulation<br/>(Combat, Skills, Quests/Task IR,<br/>Assistant, AFK, Social, Economy)"]
        Store["Persistence<br/>(one SQLite file, local and online)"]
        Data["Typed Game Data (data/)"]
    end

    subgraph Distribution["Static Hosting & Distribution (dist/)"]
        CDN["Static CDN / Pages<br/>(Ed25519 keys.xsg, channels, manifests,<br/>content-addressed blobs, packed web assets)"]
        Backup["Optional Tiered Backup Mirror"]
    end

    Schema["FlatBuffers Schemas (schema/)<br/>compiled via flatc-rs-compiler (Shuozeli/flatbuffers-rs)"]

    Electron --> CoreClient
    WebFull --> CoreClient
    WebComp --> Facade
    Facade --> App
    App --> Core
    App --> Wire

    CoreClient <-->|"Binary FlatBuffers<br/>over WebSocket"| WS
    Electron -.->|"Solo mode (--offline)<br/>local child process"| WS
    WS --> World
    World --> Store
    World --> Data

    Launcher -->|"Ed25519 verified<br/>differential updates"| CDN
    Launcher -.->|"Per-blob fallback"| Backup
    Launcher -->|"Launches installed<br/>app + content"| Electron
    WebFull -->|"On-demand packed assets<br/>(content-index v2)"| CDN

    Schema -.->|"build_support/flatc.rs"| Wire
    Schema -.->|"build_support/flatc.rs"| Runtime
    Schema -.->|"dist.fbs"| Launcher
    Schema -.->|"dist.fbs"| CDN
```

## Core Architectural Invariants

1. **Server-Authoritative Simulation**
   - All game rules — movement passability, combat math, skill cooldowns, PvP flags, quest Task IR execution, loot drops, crafting, inventory mutations, and AI assistant decisions — run on the Rust server (`server/crates/server`).
   - Clients send typed intent commands (`C2s*`) and render authoritative snapshots and deltas (`S2c*`).
   - The exact same server binary powers both the multi-player online deployment and single-player offline desktop play (`--desktop-local`).

2. **Strict Binary FlatBuffers Boundary (No JSON Serving)**
   - Production servers and static web builds **never** serve JSON over HTTP, WebSocket, or asset endpoints (enforced by compile/test ratchets in `server/crates/server/src/serving_contract.rs` and `web-companion/scripts/no-json-gate.mjs`).
   - Every gameplay message and distribution manifest is defined in `schema/*.fbs` and compiled at build time via `flatc-rs-compiler` from [`Shuozeli/flatbuffers-rs`](https://github.com/Shuozeli/flatbuffers-rs).
   - JSON is allowed strictly for static declarations, build inputs, offline tooling, and versioned durable storage — validated and lowered into typed Rust models before runtime use.

3. **Shared Client Logic Across Three Surfaces**
   - `client/crates/core`, `client/crates/app`, and `client/crates/wire` contain the protocol codec, client state reducers, projections, navigation, and assistant UI state with **no rendering or DOM dependencies**.
   - Three player surfaces share this single source of truth:
     - **Desktop (`desktop/electron/` + `client/`)**: Bevy/WASM graphical client inside Electron, with optional local server for offline solo play.
     - **Full Web (`client/` + `tools/web_assets/`)**: Same Bevy/WASM graphical client deployed statically with split WASM and on-demand packed assets.
     - **Web Companion (`web-companion/` + `client/crates/web-facade/`)**: Lightweight mobile-friendly React + Mantine UI speaking the exact same binary protocol through `web-facade`.

4. **Strict Separation Between Engine/Data (`data/`) and Client Art (`assets/`)**
   - The game server reads only typed gameplay data in `data/` (including exported sprite dimensions in `data/sprites/actor_sprites.json` and obstacle maps in `data/maps/obstacles/`) and **never** reads or serves art files (`assets/`).
   - Clients load sprites, maps, portraits, icons, and audio locally (Electron/Launcher content dir) or on demand from a static packed asset origin (Web).

5. **Cryptographically Verified Distribution**
   - Game and launcher updates use a custom TUF-inspired trust chain (`schema/dist/dist.fbs`): compile-time pinned Ed25519 root public keys → signed `keys.xsg` keyset → signed channel pointers with sequence/expiry anti-rollback → signed manifests → SHA-256 content-addressed blobs (`<= 25 MiB`, compatible with free static hosts).

## Architecture Deep-Dives

| Document | Scope |
|---|---|
| [客户端与服务端走读](client-server-walkthrough.md) | End-to-end walkthrough (Chinese): how the server runs, how the Bevy client draws a frame, how actions (动作) are chosen and timed, the full life of one skill cast, and what to reuse or replace for another game |
| [Backend / Server Game Components](server-game-components.md) | Authoritative server boot sequence, `session/` vs `world/` vs domain modules, complete backend gameplay feature catalog, and "where to edit" lookup |
| [Client Game Components](client-game-components.md) | Client 3-layer split (`core`/`app`/`web-facade`, Bevy `client/src/`, `web-companion/`), Bevy frame schedule, complete client gameplay component catalog, and "where to edit" lookup |
| [Authoritative Server](server.md) | `server/` workspace crates, startup modes, transport, and persistence infrastructure |
| [Client & Web Companion](client-and-web.md) | `client/` crate hierarchy, Bevy/WASM build pipeline, on-demand web assets, i18n pipeline, and `web-companion/` |
| [Wire Protocol & Data](protocol-and-data.md) | `schema/`, `flatc-rs-compiler` (`Shuozeli/flatbuffers-rs`), binary framing, no-JSON contract, and `data/` vs `assets/` |
| [Desktop, Launcher & Distribution](desktop-and-distribution.md) | `desktop/electron/`, `launcher/` (Tauri 2), `dist/` signing/packaging, tiered mirrors, offline bundles |
| [Testing & Verification](testing-and-verification.md) | `test-world`, semantic test DSL, browser/desktop/launcher E2E, and parity guards |
| [Operations: Player Monitoring](operations.md) | The server's `[act]` operator log (presence; chat is never logged), the read-only player dashboard (`ops/player-dashboard/`: journal follow, save poll, FlatBuffers WebSocket), and its privacy boundaries |
| [Self-Hosting & Deployment](../deployment.md) | Running your own server, web client, CDN, and website via `ops/deploy.env.example` |
