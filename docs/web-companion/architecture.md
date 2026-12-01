# XLQY Web Client (网页端) — Architecture

Companion of [design.md](design.md) (decisions live there). Components, the WASM facade, what
moves down from the Bevy binary, protocol tables, UI, ops and tests.

> The previous "companion" architecture (companion session kind, detached host, owner inbox,
> `companion.fbs`, hand-written TS wire layer) is **superseded** and not built. See
> [design §10](design.md#10-superseded-old-companion-design-kept-for-reference-only).

## 1. Components

```
client/crates/core        pure models + reducers (no Bevy/egui/browser/FlatBuffers)
  online_presence/        OnlineClient { Unknown, Desktop, Web } + indicator text      (new)
client/crates/app         session state machine (update_session), commands, effects
  session/                + SessionEvent::Kicked (newer login took over; no reconnect)  (new)
client/crates/wire        FlatBuffers ⇄ typed models (the only crate with generated types)
  session_link/           S2c → SessionEvent mapping, catalogue hydration, baseline merge,
                          WorldStore (moved down from the Bevy platform receive paths)   (new)
client/crates/web-facade  the web client's WASM module (cdylib + rlib)                  (new)
  client/                 WebClient: sans-IO driver over update_session + WorldStore
  frames/                 size-prefixed frame splitter (fail closed > 4 MiB)
  projection/             AppView / SheetView / ItemRowView / FriendRowView …
  bindings/               wasm-bindgen surface (wasm32 only): class WebFacade
client/src (Bevy binary)  graphical client; keeps rendering, input, audio, platform I/O
web-companion/            the web page (pnpm, Vite, React 19, Mantine 9, TypeScript)
  scripts/build-wasm.mjs  cargo → wasm-bindgen --target web → wasm-opt -Oz → size budget
  scripts/bundle-budget.mjs  JS/CSS gzip budget gate (175 KB / 20 KB)
  src/generated/facade/   generated JS glue + .d.ts (gitignored; the TS contract)
  src/app/                GameDriver (pump), FacadePort, view_model / play_model / social_model /
                          assistant_pages (plain snapshots), LinkMonitor (connection + latency)
  src/platform/           SocketPipe (WebSocket byte pipe), remembered account storage
  src/ui/store/           DriverProvider, useSnapshot / useLink (useSyncExternalStore)
  src/ui/                 shell/ (status bar, tabs, layout), login/, characters/, character/,
                          items/, navigation/, social/, assistant/, chat/, overlays/, feedback/
server/crates/server      session/takeover/ (new), presence projection of ClientKind;
                          player_log/ (日志 hooks, per-iteration watch, page answers)
server/crates/shared      player_log/ (durable ring buffer, typed entries, server line, fbs frames)
client/crates/core        player_log/ (paging state of the 日志 view; shared by every client)
client/crates/wire        player_log/ (request encode, page/append decode)
```

Dependency direction: `core ← app ← wire ← web-facade ← (TS page)`; the Bevy binary also sits on
`core/app/wire`. The facade has no browser dependency except the generated bindings.

## 2. The WASM facade

### 2.1 Boundary

| Direction | API (`WebFacade`, generated `.d.ts`) |
|---|---|
| UI events → WASM | `edit_account(s)`, `edit_password(s)`, `toggle_remember()`, `submit_login()`, `submit_registration()`, `select_character(i)`, `enter_game()`, `logout()`; 创建角色: `open_character_create()`, `choose_profession(v)`, `choose_gender(v)`, `edit_character_name(s)`, `submit_character_create()`, `back_to_character_select()` |
| socket → WASM | `on_open()`, `on_message(bytes: Uint8Array)`, `on_close()` |
| clock → WASM | `tick(now_ms)` (reconnect backoff, 60 s keep-alive `C2sPing`) |
| WASM → socket | `next_transport(): TransportAction.Open/Close \| undefined`, `next_outgoing(): Uint8Array \| undefined` |
| WASM → UI | `revision(): number`, `view(): AppView` |

`AppView { screen, status, account, remember_account, characters[], selected, can_create_character, create?, sheet?, play? }` (`ScreenView.CharacterCreate = 5`, `CharacterCreateView { name, profession, gender, archetype, professions[], genders[], name_min/max_bytes, name_bytes }`),
`SheetView { name, level, profession, map, presence, attributes[], equipment[], bag[],
warehouse[], friends[] }`. Only strings, booleans and 32-bit numbers cross the boundary (no
64-bit values, no FlatBuffers). The TS `view_model.ts` copies each view into plain readonly
objects and frees the wasm-heap objects immediately.

In-world events (`WebUiEvent::Game(GameEvent)`, bindings in `bindings/game.rs`):
`travel_to_map_npc(i, talk)`, `talk_to_nearby(i)`, `travel_to_portal(i)`, `stop_travel()`,
`use_item / equip_item / unequip_item / drop_item / deposit_item / withdraw_item(slot)`,
`buy_item(i, n)`, `sell_item(slot, n)`, `close_panel()`, `dialogue_say(i) / dialogue_input(s) /
dialogue_cancel() / dialogue_close()`, `assistant_start() / assistant_stop()`,
`send_chat(channel, text, to)`, `log_open() / log_more() / log_filter(category)` (日志, `PlayView.log`), and `on_map_resource(bytes)`. Added later: `browse_map(name)` /
`travel_to_browse_npc(i, talk)` (其他地图), `move_item / split_item / sort_bag / allocate_points /
store_gold`, `assistant_set_* / assistant_save / assistant_revert` (挂机设置) incl. the pages `assistant_set_filter_enabled/lines`, `assistant_discard_legacy_filter`, `assistant_set_meditation_row`, `assistant_set_escape_color`, `assistant_set_efficiency`, `assistant_set_chat` (projected as `assistant.config.pages`), and `friend_* /
team_* / guild_* / trade_*` (rows are indices into `play.social`; Rust resolves names, ids and
revisions). `PlayView` gained `social: SocialView` and `assistant.config`; `ItemRowView.detail`. All route to existing typed
commands (`ServerAction` → `xlqy_app::ClientCommand` → `xlqy_wire::encode_client_command`) or the
shared navigator's `NavCommand`s (`encode_path_request/run/move/stand`, `TalkToNpc`).
`AppView.play: PlayView { navigation, dialogue?, shop?, warehouse_open, assistant, notices, chat,
map_asset }`. The page fetches `play.map_asset` (`nav/<content hash>.fbs`, a size-prefixed
`WebMapNavDigest`: obstacle bits + friendly NPC placements, a few hundred bytes) with
`platform/static_asset.ts` — the only `fetch`, binary only — and hands it to `on_map_digest`. The
facade `build.rs` decodes every typed `S2cMapResource` frame of the graphical package
(`assets/maps/*.fbs`), reduces it with `core::MapNavDigest::from_resource`, encodes it with
`wire::encode_map_nav_digest` into `OUT_DIR/nav/` and compiles the name → file table;
`scripts/build-wasm.mjs` stages those files in `src/generated/nav/`, `scripts/copy-maps.mjs` copies them
to `dist/nav/` (per-file gzip ceiling 16 KB). `public/_headers` serves `/assets/*`, `/icons/i/*` and
`/nav/*` immutable.

### 2.2 Data flow

```
TS UI event ─▶ WebFacade.dispatch ─▶ xlqy_app::update_session ─▶ SessionEffect
                                                               ├─ Connect    → TransportAction.Open
                                                               ├─ Disconnect → TransportAction.Close
                                                               ├─ SelectCharacter → encode_select_char
                                                               └─ ScheduleReconnect → tick deadline
socket open  ─▶ on_open ─▶ encode_login(…, OnlineClient::Web)
socket bytes ─▶ FrameBuffer ─▶ decode_s2c ─▶ session_link::session_event ─▶ update_session
                                         └▶ WorldStore::receive (catalogue / baseline / apply_s2c_to_world)
                                              baseline ⇒ SessionEvent::EnteredGame
view() ─▶ projection::project_app(session, world)
```

Malformed frames are dropped and counted (`rejected_frames`); an oversized prefix drops the
stream and goes through the normal reconnect path. A kick never reconnects.

## 3. What moves down

| Logic | Was | Now / plan |
|---|---|---|
| S2c → session events (login ok/fail, select fail, create result, kick) | duplicated in `src/platform/native/inbound/session.rs` and `src/platform/web/mod.rs` (+ `web/lobby.rs`) | **moved (phase 1)** → `xlqy_wire::session_link::session_event` |
| Catalogue hydration of the baseline, baseline merge, placement-baseline decision | duplicated in `src/platform/native/inbound/world.rs` and `src/platform/web/mod.rs` | **moved (phase 1)** → `session_link::{hydrate_from_catalogue, merge_baseline, WorldStore}` |
| Item requirement/stat models | `core/src/world.rs` | moved to `core/src/item_catalogue/requirements.rs` (keeps `world.rs` under its size ceiling) |
| Run destination, snapshot placement policy | `src/movement_sync/run_destination/`, `snapshot_policy.rs` | **moved (phase 3)** → `core::navigation::{source_run_destination, should_apply_world_snapshot}` |
| Interaction approach policy (talk/attack/pickup rectangles, blocked-NPC retry cells) | `src/movement_sync/interaction_policy.rs` | **moved (phase 3)** → `core::navigation::interaction` |
| Path reply decision (stale, follow, boundary step-in, retry cell, apply here, give up) | inline in `src/main.rs` `ws_drain` | **moved (phase 3)** → `core::navigation::plan_path_reply`; Bevy adapter `movement_sync::apply_path_reply` |
| Per-frame Run prediction (40 ms ticks, 5-tick cap, 220 px leash) | inline in `walk_system.rs` | **moved (phase 3)** → `core::navigation::advance_route_frame` (`MOVE_LEASH`) |
| Route follower for a text client (path request → Run → Move per waypoint → Stand → talk) | — | **new** `core::navigation::Navigator` (sans-IO, `NavCommand`s) over the shared pieces above |
| Dialogue replies (继续/选择/输入/取消/结束) | `src/action_dispatch.rs` | **moved (phase 3)** → `xlqy_app::dialogue_response` |
| 仙侣助手 phase / stop-reason text | `src/assistant/status.rs` | **moved (phase 4)** → `core::assistant::runtime_text` (Bevy labels delegate) |
| Graphical Walker resource (retarget during Run, server motion sampling, jump, camera) | `src/movement_sync/walker.rs`, `walk_system.rs`, `path_request.rs` | still Bevy; it now calls the shared decisions |
| Assistant config editor (`AssistantConfigEditor`) | `src/assistant/{config,basic,…}/` | **moved (phase 4)** → `xlqy_wire::assistant_editor` (+ `encode_save`, `BasicToggle`); desktop file import stays in `src/assistant/config_import` |
| Item hint text (`KmItem::DrawHint` lines) | `src/screen_ui/inventory/view.rs`, `food_hint.rs` | **moved (phase 2)** → `core::item_hint::hint_lines` (`HintTone` → Bevy colours) |
| Cross-map route planner | — | **new** `core::navigation::portal_route::PortalGraph` over the facade's build-time portal table (`build_support/portal_table.rs`) |
| Map grid / passability window | `src/movement_sync/map_grid.rs` | phase 3 → `core::map_resource` |
| Assistant window state, config editor, statistics | mostly in `core::assistant` already; glue in `src/assistant/` (config file import is desktop-only) | phase 4: reuse core; move remaining non-UI glue |
| Reconnect scheduling, latency probe | `src/runtime/reconnect`, `src/runtime/latency` | facade has its own small sans-IO equivalents; phase 6 merges them into `app` |

Rule: a module moves only as a complete folder with its tests, and the Bevy owner switches to
it in the same change (client `AGENTS.md`).

## 4. Protocol

| Table | Field (appended) | Meaning |
|---|---|---|
| `C2sLogin` | `client_kind: ClientKind` | 0 = legacy/unspecified, 1 = desktop, 2 = web |
| `FriendEntry` | `online_client: ClientKind` | friend's client while online |
| `GuildMemberView` | `online_client: ClientKind` | member's client while online (also in `S2cGuildMemberDelta`) |
| `TeamMember` | `online_client: ClientKind` | member's client |
| `SnapChar` | `online_client: ClientKind` | own client (login baseline) |
| `C2sRegister` | `client_kind: ClientKind` | registering client (presence label only; never takes over) |
| `S2cEnterMap` | `portals: [MapPortalView]` | map-exit markers of the new map (source transition-trap centres) |
| `AnyC2s` (appended) | `C2sPlayerLogRequest` | 日志 page request: `before_seq` (0 = newest), `limit` (≤ 50), `category` |
| `AnyS2c` (appended) | `S2cPlayerLogPage`, `S2cPlayerLogAppend` | 日志 page answer / live entries (`player_log.fbs`, [design §12](design.md#12-日志--per-character-event-log-2026-11-18-w8)) |

Server model: `xlqy3_shared::models::ClientKind` (`from_u8`, `presented`, `may_take_over`,
`presence_label`), `PlayerState.online_client` (`#[serde(skip)]`), `PartyMember.online_client`,
`GuildMember.online_client` (`#[serde(skip)]`). `ActiveCharacterSession.takeover` is a
`SessionTakeover` signal (`tokio::sync::Notify`) watched by the game loop.

### 4.1 Takeover sequence

```
web C2sLogin(kind=Web) ─▶ login_step: version ✓ name ✓ password ✓
                          request_account_takeover(account) ─▶ old session's game loop:
                                write S2cKick{您的帐号已在别处登录}; break → save + unregister
                          wait ≤ 10 s for release ─▶ LoginOk ─▶ select ─▶ admit (online_client = Web)
                          ─▶ publish friend / guild presence (网页端在线)
old client: S2cKick ─▶ SessionEvent::Kicked ─▶ login screen, no reconnect
```

## 5. Icons

`ItemInstance.icon` / `ItemDef.visual_asset_id` = `item-visual/<16 hex>` → facade `icon_id` =
`<16 hex>` (anything else → empty, no image) → `/icons/i/<id>.png`. `scripts/copy-icons.mjs`
copies `assets/items/*.png` (1,145 files, 4.5 MB) into `dist/icons/i/`; Pages serves them with
`Cache-Control: public, max-age=31536000, immutable` (phase 6 `_headers`).

## 6. UI (React + Mantine, design W7)

- **Thin TS.** `GameDriver` pumps the facade; `useSnapshot()` subscribes to its revision-gated plain
  snapshot through `useSyncExternalStore`. Components only render projections and call `GameDriver`
  methods (or `driver.inventory` / `assistantConfig` / `social`). Page-only state lives in React:
  the open tab, the 社交 section, a 私聊 target, local form drafts (text fields commit to the facade on
  blur), and which dialogue node was hidden with 结束对话. Display helpers only: `status_line.ts`
  reads 生命/内力/金钱 from the sheet rows, `fresh_lines.ts` picks new log lines for toasts.
- **Feedback.** `DialogsProvider` gives `confirm()` / `prompt()` modals (replacing `window.confirm/prompt`);
  `useGameToasts` diffs snapshots into `@mantine/notifications` toasts.
- **Connection.** `LinkMonitor` (transport only) tracks open/closed and an approximate response time:
  first sent frame → next received frame, smoothed (also timed by the 60 s `C2sPing`). It never reads
  frame contents.
- **Layout.** `app.css` (no Mantine AppShell: it emits `<style>`): sticky header, fixed bottom tabs,
  sidebar ≥ 48em, safe-area insets. Mantine CSS is imported per component (`styles/mantine.css`).
- **CSP.** See [design §8](design.md#8-security-and-ops): no inline styles or `<style>` elements needed.

## 7. Ops

- Build: `pnpm run build` (= wasm + typecheck + vite + bundle budget + icons + maps + no-JSON gate).
  WASM: no size budget since 2026-11-19 (user decision); the build only prints the size. JS/CSS budget
  (`scripts/bundle-budget.mjs`): 175,000 / 20,000 bytes gzip; measured 2026-11-17: JS 160.5 KiB
  (react 66, mantine 68, app + facade glue 27) and CSS 16.1 KiB gzip. Vendor chunks (`react`, `mantine`)
  are split so returning phones keep them cached.
- Tooling: `wasm-bindgen` CLI must match `client/Cargo.lock` (0.2.127); the script finds it on
  `PATH`, via `WASM_BINDGEN`, or in trunk's cache. `wasm-opt` optional.
- Local runs: server bound to the Tailscale IP, page served by `serve-lib`, MagicDNS URLs
  ([codelabs](codelabs.md)).
- Deploy (phase 6): Pages project at `m.example.com`; add the origin to `XLQY_WEB_ORIGINS`.

## 8. Testing

| Layer | Tests |
|---|---|
| Shared codec | `server/crates/shared/tests/client_kind_wire.rs` (web login round-trip, legacy frame = Unspecified, friend list, ABI values, labels) |
| Server units | `session/takeover/tests.rs` (signal scope, web takeover with right password, wrong password leaves session, release timeout, legacy refusal), guild/party/friend presence tests |
| 日志 | shared `player_log/tests.rs` (ring cap 1000, paging/filter/clamp, storage round trip, unknown version / malformed fail closed, texts, frames); server `player_log/tests.rs` (watch: level, pet, death, quests, gold threshold + explained gold, 挂机, receipts once; append push once; page + throttle; trade both sides), `session/player_log_tests.rs` (kill reward, shop, receipt drain), `db/player_log_tests.rs` (save v10 round trip, v9 migration, missing log / unknown version fail), `task_ir` 强化 assertion; `production_e2e/web_player_log.rs` (kill pushed live; 元宝 purchase + 欧冶子 upgrade logged, pages newest first with cursor and 交易 filter, survives restart); core/wire/facade `player_log` tests; TS `test/ui_log.test.tsx`; `scripts/browser-log-smoke.sh` |
| Server E2E | `server/crates/server/tests/production_e2e/web_client.rs`: web login enters the world; desktop→web→desktop takeover (kick + friend sees 客户端在线 → 网页端在线 → 客户端在线 + self indicator); legacy client cannot take over |
| Client | `core::online_presence` tests, `app` kicked tests, `wire::session_link` tests, client ratchets |
| Facade (native) | `client/crates/web-facade`: login frame with `client_kind=Web`, lobby, enter world, kick without reconnect, reconnect backoff, malformed/oversized frames, keep-alive, projections (indicator, attributes, slot names, icon ids, friend presence) |
| TypeScript | `web-companion/test/`: driver pump (open/login/close/text-frame refusal/remember), view-model copy + free (incl. 挂机设置 pages), storage, icons, link monitor, toast diffing, real WASM in Node |
| Components | vitest + Testing Library on happy-dom (`test/ui_*.test.tsx`, Mantine `env="test"`): 丢弃 gated by the confirm modal (cancel / confirm), status bar updates, tab switching, NPC dialogue modal reply + 结束对话 hide, invitation pop-up 同意, 离开队伍 and 放弃更改 confirmations, 注册 (password twice) |
| Browser | `web-companion/scripts/browser-{smoke,social-smoke,register-smoke}.sh` via the headless E2E Chromium (`tools/e2e/headless-chrome.sh`) + pwright against a local server and a `serve-lib` route (shared helpers `smoke-lib.sh`; each asserts zero CSP violations). `scripts/cdp-mobile-shot.mjs` takes 375×812 screenshots over the loopback CDP and checks for horizontal overflow |

All tests follow Arrange-Act-Assert.
