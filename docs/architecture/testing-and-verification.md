# Testing & Verification Architecture

XLQY uses a layered verification pyramid designed so fast, deterministic Rust tests catch protocol and simulation regressions first, while semantic and browser E2E suites verify real rendering, UI flows, and packaging.

```mermaid
flowchart TB
    L1["Layer 1: Unit & Reducer Tests<br/>server crates, client/crates/{core,app,wire}, dist, launcher-core, Electron JS"]
    L2["Layer 2: Deterministic World & Semantic Tests<br/>server/crates/test-world + declarative scenario fixtures (virtual clock)"]
    L3["Layer 3: Protocol & E2E Harness<br/>server/crates/e2e (real WS server + binary FlatBuffers client)"]
    L4["Layer 4: Browser & Visual E2E<br/>client/test/* (Chrome CDP / Playwright against live server + WASM)"]
    L5["Layer 5: Distribution, Launcher & Offline Bundle E2E<br/>launcher/e2e/* + xlqy-launcher-verify (macOS & Windows)"]
    Guards["Invariant Ratchets<br/>no-JSON-serving, FlatBuffers wire compat, icon provenance, i18n coverage"]

    L1 --> L2 --> L3 --> L4 --> L5
    Guards -.-> L1
    Guards -.-> L4
```

## Verification Layers

### 1. Fast Unit & Crate Tests
- **Server (`cd server && cargo test --release`)**: Combat math, skill taxonomy, potion scaling, PvP rules, Task IR execution, assistant slot timers, SQLite persistence, Origin allowlist, and the no-JSON-serving contract (`serving_contract.rs`).
- **Client logic (`cd client && cargo test --release --workspace --exclude xlqy-bevy`)**: FlatBuffers wire round-trips, `core` reducers and projections, i18n lookups, movement/navigation, and `web-facade`.
- **Distribution & Launcher (`cd dist && cargo test --release`, `cd launcher && cargo test --release -p xlqy-launcher-core`)**: Ed25519 envelope signing/rejection, keyset rotation, anti-rollback/expiry, vtable backward compatibility (`channel_codec.rs`), tiered mirror cooldown/fallback, journaled recovery, and secret redaction in diagnostics.
- **Desktop shell (`cd desktop/electron && node --test *.test.js`)**: Play-mode parsing, locale handling, local server child lifecycle, remote asset resolution, and log rotation.
- **Web companion (`cd web-companion && pnpm test`)**: CSP generation, no-JSON build gate, and UI component tests.

### 2. Deterministic Test Worlds & Declarative Semantic Scenarios
- **`server/crates/test-world`**: Defines validated JSON world fixtures (maps, accounts, characters, monsters, items, quest states) materialized into fresh test server instances.
- **Simulation clock (`server/crates/server/src/simulation_clock.rs`)**: Advances server ticks deterministically without wall-clock sleeps, making cooldown, buff expiry, assistant cadence, and offline settlement tests fast and flake-free.
- See [Declarative Semantic Test System](../declarative-semantic-test-system.md) and [Semantic Test DSL Design](../semantic-test-dsl-design.md).

### 3. Browser & Visual E2E (`client/test/`)
- Drives the compiled Bevy/WASM client in a dedicated headless/CDP Chrome instance against a live local server.
- Covers main-story quest walkthroughs (`scenario-review/`), daily loops, AI assistant edge cases, mounting/pet/equipment visuals, and PvP interactions.
- See [Visual E2E Harness](../visual-e2e-harness.md).

### 4. Launcher & Distribution E2E (`launcher/e2e/`)
- Spins up throwaway Ed25519 root/release keys, publishes real signed builds to a local HTTP server, and runs full Setup → fresh install → interrupted-resume → differential update → self-update → rollback-rejection → offline bundle install flows on both macOS and Windows.
- `xlqy-launcher-verify` verifies live CDN and backup-mirror integrity end-to-end without mutating local installs.

### 5. Invariant Ratchets & Provenance Audits (`tools/`)
- **No-JSON serving**: Enforced in `server/crates/server/src/serving_contract.rs`, `web-companion/scripts/no-json-gate.mjs`, `tools/web_assets/web_deploy_tree.py`, and `site/build.py`.
- **FlatBuffers schema compatibility**: `dist/crates/xlqy-dist-core/src/channel_codec.rs` pins vtable slot indices and wire bytes so newer channel pointers remain readable by older launchers.
- **Asset & data provenance (`tools/check_item_icon_mapping.py`, `tools/parity_audit/`)**: Verifies item icon mappings, actor sprite registries, and game-rule parity against structured source tables.
