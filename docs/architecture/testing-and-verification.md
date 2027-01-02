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

## Test suites, tiers and CI

Every suite is listed once in [`tools/test/suites.toml`](../../tools/test/suites.toml)
with its category, tier, command, needs and rough duration, and
[`tools/test/run.py`](../../tools/test/run.py) runs them:

```bash
uv run tools/test/run.py list                  # every suite, and whether this machine can run it
uv run tools/test/run.py run                   # the pr tier: what CI runs
uv run tools/test/run.py run --tier release    # pr + nightly + release
uv run tools/test/run.py run server python-tools
uv run tools/test/run.py check                 # the manifest is valid and ci.yml runs every pr suite
```

| Category | What it holds |
| --- | --- |
| `rules` | Server rules, shared crates, the Bevy client |
| `dist` | Signing, key rotation, anti-rollback, mirrors, resume |
| `frontend` | Electron shell, web companion, web loader |
| `tools` | Parity audits against the original, icon provenance, i18n, and the browser E2E scripts' own logic |
| `server-e2e` | A real server with a binary FlatBuffers client |
| `browser-e2e` | The real client in a browser against a live server |
| `platform` | Packaging, launcher, Windows and network conditions end to end |

| Tier | When | Rule |
| --- | --- | --- |
| `pr` | Every pull request and push to `main` | Offline, minutes, no private inputs; each suite names its CI job |
| `nightly` | Unattended on a test machine | Live servers on throwaway SQLite files, a CDP browser |
| `release` | Before every release | Nightly plus the private inputs, Windows and the slow link |
| `manual` | Only by name | Needs a person, a device or a long run |

Tiers are cumulative (`--tier release` also runs `pr` and `nightly`).

- **CI.** Each job in `.github/workflows/ci.yml` runs
  `run.py run --ci-job <job> --strict`, so a missing tool fails instead of
  skipping. `run.py check` (in the python job) and
  `tools/tests/test_test_suites.py` fail when a `pr` suite is not run by its
  job, or a job runs suites that are not in the manifest.
- **Storage.** No suite needs a database service. Every server test and
  E2E harness run gives the server its own SQLite file in a temp directory
  (`--storage-url sqlite:/absolute/path` or `XLQY_STORAGE_URL`) and deletes
  it, with its `-wal`/`-shm`, afterwards. The server has no default storage,
  so a plain `cargo test` never writes into a developer's own save.
- **Private inputs.** The public tree has no original art (`assets/`) and no
  original sources beside it (`../Usr`, `../xlqy3`). A test that reads them
  skips when that input is absent, and fails when it is present but wrong:
  - pytest: the repository `conftest.py` reports a `FileNotFoundError` under
    an absent private root as a skip with the missing path;
  - Rust and node tests check for the input and skip that part;
  - `XLQY_REQUIRE_PRIVATE_INPUTS=1` turns every such skip into a failure. The
    `parity-private` release suite runs that way.

  The Bevy client cannot build without `assets/` (its `build.rs` reads
  `assets/asset-registry.json`) and the CJK fonts it embeds from
  `client/assets/fonts`, so `client-bevy` is a release suite.
- **Not automated yet.** These are listed with `how` and the runner reports
  them as not automated:
  - the `*_pwright_e2e` / `*_browser_e2e` server tests (their ignore reasons
    still ask for the dedicated Chrome CDP profile);
  - the launcher E2E (throwaway keys and builds);
  - the Windows client and the slow link (no scripts).

## Verification Layers

### 1. Fast Unit & Crate Tests
- **Server (`cd server && cargo test --release --workspace --features xlqy3-server/test-world-harness`)**: Combat math, skill taxonomy, potion scaling, PvP rules, Task IR execution, assistant slot timers, SQLite persistence, Origin allowlist, and the no-JSON-serving contract (`serving_contract.rs`).
- **Client logic (`cd client && cargo test --release --workspace --exclude xlqy-bevy`)**: FlatBuffers wire round-trips, `core` reducers and projections, i18n lookups, movement/navigation, and `web-facade`.
- **Bevy client (`cd client && cargo test --release -p xlqy-bevy`, needs `assets/` and `client/assets/fonts`)**: screen UI, render plans, movement sync and platform glue.
- **Distribution & Launcher (`cd dist && cargo test --release`, `cd launcher && cargo test --release -p xlqy-launcher-core`)**: Ed25519 envelope signing/rejection, keyset rotation, anti-rollback/expiry, vtable backward compatibility (`channel_codec.rs`), tiered mirror cooldown/fallback, journaled recovery, and secret redaction in diagnostics.
- **Desktop shell (`cd desktop/electron && node --test *.test.js`)**: Play-mode parsing, locale handling, local server child lifecycle, remote asset resolution, and log rotation.
- **Web companion (`cd web-companion && pnpm test`)**: CSP generation, no-JSON build gate, and UI component tests.

### 2. Deterministic Test Worlds & Declarative Semantic Scenarios
- The [movement and crafting acceptance matrix](../qa/movement-materials.md) maps player stories to reproducible steps, expected outcomes, named tests and device checks.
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

### 6. Operations: the Player Dashboard and the Operator Log
- **Suites** (`pr` tier):
  - `ops-player-dashboard` runs `cargo test --release`. It covers session lines, the save-poll SQL on an SQLite file shaped like the save (through a fake remote that prints rows the way `sqlite3 -ascii` does), journal export parsing, `[act]` lines, the activity rules, the report, the HTTP no-JSON guard, the live WebSocket with its origin check, and freshness of the generated TypeScript.
  - `ops-player-dashboard-web` runs `pnpm run check`. It decodes the Rust-encoded report and detail fixtures, tests live-socket reconnects and rendering, builds, and runs the no-JSON gate.
  - `ops-alert-relay` runs `cargo test --release` for the alert relay. Its alert rules are played with `ops/alert-relay/alerting/test.sh`, which needs `promtool` and is not in CI.
- **The server's `[act]` lines** have unit tests in `activity_log.rs`. To see them from a real server binary, pass the production E2E server's log through:

  ```bash
  XLQY_E2E_SERVER_STDOUT=1 XLQY_E2E_RUST_LOG=info cargo test --release -p xlqy3-server \
    --features test-world-harness --test production_e2e chat_team -- --nocapture --test-threads=1 2>&1 | grep '\[act\]'
  ```

- **Browser E2E against a release client.** The production E2E browser cases read the variables listed in `server/crates/server/tests/support/browser_env.rs`. A release web tree from `tools/web_assets/build_web_client.sh` (Pages layout, art included), served by serve-lib on the tailnet address, gives both `XLQY_REVIEW_URL` and `XLQY_STATIC_ASSET_BASE`. This tests a new server against the client players already have.
- Architecture: [operations.md](operations.md). Hands-on: [`ops/player-dashboard/CODELAB.md`](../../ops/player-dashboard/CODELAB.md).
