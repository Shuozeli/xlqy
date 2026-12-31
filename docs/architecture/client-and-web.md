# Client & Web Companion Architecture (`client/`, `web-companion/`)

All client surfaces share a single Rust logic core (`client/crates/*`) so gameplay state, protocol decoding, projections, and localization never diverge between the graphical desktop/web client and the lightweight mobile web companion.

## Crate Decomposition (`client/`)

```mermaid
flowchart TB
    Bevy["client (xlqy-bevy)<br/>Bevy + egui WASM graphical client"]
    WebComp["web-companion/<br/>React + TypeScript + Mantine UI"]

    Facade["client/crates/web-facade<br/>wasm-bindgen API + view projections"]
    App["client/crates/app<br/>Session lifecycle, command builders,<br/>companion & assistant tracking"]
    Core["client/crates/core<br/>Serde-free domain model, reducers,<br/>projections, navigation, i18n"]
    Wire["client/crates/wire<br/>FlatBuffers encode/decode<br/>(schema/protocol/*.fbs)"]
    Testkit["client/crates/testkit<br/>Shared test builders & assertions"]

    Bevy --> App
    Bevy --> Core
    Bevy --> Wire
    WebComp --> Facade
    Facade --> App
    Facade --> Core
    Facade --> Wire
    App --> Core
    App --> Wire
    Testkit --> Core
    Testkit --> Wire
```

| Crate | Purpose |
|---|---|
| `client/crates/wire` | Generates and wraps Rust FlatBuffers codecs from `schema/protocol/*.fbs` via `build_support/flatc.rs`. Handles binary WebSocket frame encoding/decoding. |
| `client/crates/core` | Pure, serde-free Rust game state (`model/`, `world/`, `reduce.rs`, `view/`), combat/skill/equipment/quest/shop/welfare projections, client-side navigation & remote motion smoothing, PK mode state, item hints, and compiled i18n lookup (`i18n/`). |
| `client/crates/app` | Higher-level session orchestration (`session/`, `client/`, `command/`, `companions/`, `assistant_statistics/`) connecting transport events to `core` reducers and emitting typed commands. |
| `client/crates/web-facade` | Thin `wasm-bindgen` facade exposing typed commands and view models to `web-companion/`. Keeps all gameplay logic in Rust instead of duplicating it in TypeScript. |
| `client/crates/testkit` | Reusable fixtures and helpers for fast unit/reducer tests without spinning up Bevy or a browser. |
| `client/src/` (`xlqy-bevy`) | Full graphical Bevy → WASM client. Built with `trunk build --release` for both browser play and Electron desktop packaging. |

## Graphical Client Layers (`client/src/`)

For the full client-side gameplay component handbook (covering `core/`, `app/`, `web-facade/`, Bevy `client/src/`, `web-companion/src/ui/`, and a "where to edit" cheat sheet), see [Client Game Components](client-game-components.md).

- **Platform & Runtime Config (`platform/`, `runtime/`, `runtime_config/`)**:
  - Resolves server endpoints (`xlqy-ws-url`, `xlqy-server-http-base`) and asset origin (`xlqy-asset-base`, `xlqy-content-index`) from `<meta>` tags, query params, or Electron shell config.
  - Supports **on-demand asset streaming** (`platform/package_assets/`): reads a compact binary content index (`assets/content-index-<hash>.bin`), fetches only the packed sprite/map/UI blobs needed for the active map and UI panels, and caches them in the browser.
- **Movement, Pathfinding & Camera (`movement_sync/`)**:
  - Local grid pathfinding (`map_grid.rs`, `local_route.rs`), hero locomotion/jump/run lifecycle (`walk_system.rs`, `walker.rs`, `jump/`, `run_lifecycle.rs`), server path reconciliation (`path_request.rs`, `path_reply.rs`), peer manual path interpolation (`peer_manual_path/`), and map-clamped follow camera (`camera.rs`).
- **World Rendering, Animation, VFX & Audio (`game_render/`, `presentation/`, `resource_presentation/`, `player/`, `music/`, `source_font/`)**:
  - Tile maps & weather (`game_render/{map,weather}`), depth-sorted actors (`game_render/{actors,scene_order}`), paperdoll cloth/mount overlays, overhead name/guild/PK labels and `!`/`?` task marks, per-action sprite prefetching, attack swings & spell casts (`game_render/{local_swing,cast_motion}`, `player/cast_animation.rs`), floating damage/heal numbers (`hurt_numbers/`), spell & map VFX (`game_render/vfx/`, `presentation/`), harvestable resource nodes (`resource_presentation/`), per-map BGM (`music/`), and bitmap/CJK font rendering (`source_font/`).
- **Game UI & HUD (`screen_ui/`, `game_ui/`)**:
  - Login/character creation/play-mode switch (`screen_ui/session/`), HUD (`screen_ui/hud/`: status bars & PK mode, minimap, activity shortcuts, quick-key bar, cast bar, cooldown clocks, chat, team list, player context menu), feature panels (`character`, `inventory`, `storage`, `skills`, `tasks`, `dialogue`, `npc_search`, `shop`, `life_skill`, `equipment_refine`, `equipment_upgrade`, `trade`, `vending`, `assistant`, `social`, `guild`, `ranking`, `player_log`, `system`), window z-order (`window_stack/`), IME input, and localized UI image loading (`image_locale.rs`).
- **Input, Combat Interaction & Assistant (`action_dispatch.rs`, `entity_interaction.rs`, `control_state/`, `corpse_peeling/`, `item_preparation/`, `preparation_lifecycle/`, `assistant/`, `action_observation/`)**:
  - Translates mouse clicks, hotkeys, and drag-and-drop into validated `C2s*` commands, resolves PvP attack-vs-follow clicks via `xlqy_core::pk_mode::can_pk`, handles corpse peeling (`剥皮`) and item preparation flows, loads/imports local AI assistant profiles (`assistant/`), and exposes structured observation hooks for E2E tests (`action_observation/`).
- **Links to the website's guide (`core/src/guide_links/`, `screen_ui/guide_link.rs`)**:
  `links.tsv` is the one table topic → page and heading; the core also says which window or tab has which topic (`desktop.rs`, `phone.rs`). The 「?」 in a window's head and the list in 帮助 send `UiEvent::OpenGuide(topic)`: a topic, never an address. The platform opens it: a new tab on the web, the system's browser on the desktop (`platform/*/guide_page.rs`) and on the phone (`godot-client/src/tutorial_page.rs`); without a network it says so in the chat. `site/build.py` stops when a page or heading of the table is not in the built website.

## Web Build & On-Demand Assets (`tools/web_assets/`)

The Bevy WASM binary exceeds static-host single-file limits (~36 MB raw vs. 25 MiB on Cloudflare Pages Free). `tools/web_assets/build_web_client.sh` + `web_deploy_tree.py`:
1. Runs `trunk build --release --public-url /`.
2. Packs `assets/` into content-addressed packs (`export_web_assets.py --pack`) with a binary v2 index (`assets/content-index.bin` + content-hashed `assets/content-index-<blake2b>.bin` to avoid stale CDN caches).
3. Splits the `.wasm` module into `<= 16 MiB` `.part<N>-<hash>.wasm` chunks joined at startup by `client/web/loading.js` with a byte-level progress bar.
4. Enforces the no-JSON-serving gate (`web-companion/scripts/no-json-gate.mjs`).

See [Web On-Demand Assets](../web-on-demand-assets.md) for the full design.

## Internationalization (i18n) Pipeline (`build_support/`, `tools/i18n/`, `data/i18n/`)

- Source strings live in Chinese (`zh`), with full English (`en`) support across the Bevy client, web companion, Electron shell, and Tauri launcher.
- `tools/i18n/inventory.py` extracts translatable literals and data strings into `data/i18n/source/`.
- `data/i18n/en/*.json` holds compiled translation catalogs (glossary, UI, server messages, quests, dialogues, item descriptions) compiled into the binaries at build time by `build_support/i18n_*.rs` — **no runtime JSON fetching**.
- See [English i18n Design](../design/i18n-english.md) for details.

## Web Companion (`web-companion/`)

A mobile-friendly React + TypeScript + Mantine companion client designed for low-bandwidth play (no map image downloads):
- Calls into `client/crates/web-facade` (compiled to WASM) over the same binary FlatBuffers WebSocket (`/ws`, identifying as `ClientKind::Web`).
- Strict Content Security Policy (`web-companion/scripts/csp.mjs`) and response headers (`web-companion/public/_headers`).
- See [Web Companion Architecture](../web-companion/architecture.md) and [Design](../web-companion/design.md).
