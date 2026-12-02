# XLQY Web Client (网页端) — Design

Status: **accepted direction, phase 1 built** (2026-11-17). Replaces the "web companion"
design of the same day (see §10, *Superseded*).
Companion docs: [README](README.md) · [architecture](architecture.md) · [tasks](tasks.md) ·
[codelabs](codelabs.md) · [preview](index.html)

The web version is a **normal game client**, exactly like the desktop client: the same
login, the character is online in the world, and every feature is available (挂机 through
the server-side 仙侣助手, items, equipment, warehouse, shops, quests/dialogue, chat,
friends, guild, trade, …). The only difference is presentation: a **simple text web page**
(text plus standard HTML controls), no map and no sprite rendering.

---

## 0. Decisions

### 0.1 User decisions (2026-11-17)

| # | Decision |
|---|---|
| W1 | The web client is a normal client: same login, online in the world, all features. Text-only presentation. |
| W2 | Self, friends, guild and team see which client a character uses: 「客户端在线」 / 「网页端在线」. |
| W3 | Same account on both clients behaves like a second login: the **newer login takes over**, the indicator updates. |
| W4 | Movement on the web is text navigation: pick a map / NPC / area from lists; the shared logic auto-paths there with the normal movement rules (as 寻路). 挂机 runs through the assistant. |
| W5 | Shared client logic (client `core`, `app`, `wire`, plus non-render logic that moves down from the Bevy binary) is compiled to **WebAssembly**. TypeScript/React only renders typed projections and sends typed UI events. No game logic in TS. |
| W6 | The page is a **simple web page**: system font, standard controls, mobile-friendly. No original game UI art, skins, dot fonts, frames or effects; it does not imitate the desktop client's look. Item icons by id are allowed. |
| W7 | (2026-11-17, user feedback "must scroll to the bottom to use things") The page is a **mobile-first app UI in React 19 + Mantine 9**: fixed status bar (name, level, 生命/内力 bars, 金钱, map, 网页端在线, 挂机, connection), bottom tabs 人物/背包/导航/社交/助手/聊天 (sidebar from 48em), confirmation modals for consequential actions, item detail drawer, toasts, NPC 对话 and invitations as pop-ups, navigation progress in the header. **No map images or other heavy downloads** (mobile data); JS/CSS have a gzip budget gate. A game picture via a local render worker is deferred. |
| W8 | (2026-11-18) **日志**: the server keeps each character's latest 1,000 events (kills, drops, items gained/lost, 强化, trades, quests, level-ups, deaths, gold, 挂机); both clients see the same log, including what the server-side 仙侣助手 did. The web shows it as a 日志 tab (§12). |

### 0.2 Earlier decisions that still apply

| # | Decision | Status |
|---|---|---|
| D1 | Domain **`m.example.com`** (Cloudflare Pages, static only); game traffic to the existing `wss://game.example.com/ws`, Origin added to `XLQY_WEB_ORIGINS`. | kept |
| D9 | Original item icons public on the static site, by content id: `/icons/i/<16 hex>.png`, immutable. | kept |
| D2 | "Remember me" opt-in 7-day resume token. | **replaced**: like the desktop 记住账号, only the account name is remembered (localStorage, opt-in checkbox). The password is never stored. A resume token is not needed because the web login is the normal `C2sLogin`. |
| D7/I1–I5 | Separate idle mechanics (life-skill queue, sign-in, …). | **dropped**: 挂机 and life skills come from the shared game (仙侣助手 runs server-side; gathering/crafting are normal game actions). |
| D3–D6, D8 | Companion presence 「手机在线」, warehouse/sell/combat restrictions, follow-the-desktop character. | **dropped**: the web is a full client; normal game rules apply (warehouse needs the 客栈 NPC, selling needs a shop, …). |

---

## 1. Architecture summary

Detail: [architecture.md](architecture.md).

```
Phone / desktop browser ──https──▶ m.example.com (Pages: index.html, JS, CSS, facade .wasm, /icons/i/*.png)
        │
        │  wss://game.example.com/ws  (binary size-prefixed FlatBuffers only; C2sLogin.client_kind = Web)
        ▼
  xlqy3-server (unchanged session model: login → lobby → select → game loop)

Inside the page:
  React + Mantine UI ─typed UI events─▶ WebFacade (WASM: client/crates/web-facade)
        ▲                                   │ uses xlqy-app session reducer, xlqy-wire codec +
        └──── typed projections (AppView) ──┘ session_link world store, xlqy-core models
  WebSocket = dumb byte pipe owned by TS (open/close/send/receive bytes only)
```

- **No new session kind on the server.** The web logs in with the normal `C2sLogin`, selects
  a character, and runs in the normal game loop. Everything the desktop can do is reachable
  by sending the same `C2s*` commands the desktop sends — built by the same Rust code.
- **Sans-IO facade.** The WASM module never touches browser APIs; the page pumps socket events
  and the clock through it. That keeps all logic natively testable (`cargo test`).

## 2. Protocol changes (append-only)

| Schema | Change |
|---|---|
| `common.fbs` | new `enum ClientKind : uint8 { Unspecified = 0, Desktop = 1, Web = 2 }` |
| `C2sLogin` | appended `client_kind: ClientKind` (absent on older clients = `Unspecified`) |
| `FriendEntry`, `GuildMemberView`, `TeamMember` | appended `online_client: ClientKind` |
| `SnapChar` | appended `online_client: ClientKind` (self indicator in the login baseline) |
| `C2sRegister` | appended `client_kind: ClientKind` (web registration, 2026-11-17) |
| `S2cEnterMap` | appended `portals: [MapPortalView]` (map-exit markers; login `SnapPortal` filled too) |
| `S2cKick` | existing message, now sent to a session replaced by a newer login |
| `player_log.fbs` (new) | `C2sPlayerLogRequest`, `S2cPlayerLogPage`, `S2cPlayerLogAppend`, `PlayerLogEntry`, enums `PlayerLogCategory` / `PlayerLogKind` — appended at the end of `AnyC2s` / `AnyS2c` (2026-11-18, §12) |

Rules:

- The server stores the kind per session (`PlayerState.online_client`, process-local, never
  persisted). Legacy `Unspecified` is shown as desktop.
- Indicator text: `Desktop` → 「客户端在线」, `Web` → 「网页端在线」; offline → 「离线」.
- No new union members. 注册 on the web sends `C2sRegister` with the appended `client_kind`
  (2026-11-17); `S2cEnterMap` gained the appended `portals: [MapPortalView]` (map-exit markers).

## 3. Login and takeover

1. `C2sLogin{account, password, version, client_kind}` → same validation order as today.
2. If the account has a live session and the new client is `Desktop` or `Web`: verify the
   password **first**, then signal the live session(s). The old connection gets
   `S2cKick{"您的帐号已在别处登录"}`, leaves through its normal exit path (save, release),
   and the new login continues once the account is free (up to 10 s, else
   「您要登录的帐号已经在线」).
3. A wrong password never disturbs the live session.
4. **Legacy clients (`Unspecified`) keep the original refusal** 「您要登录的帐号已经在线」 and
   cannot take over. Reason: clients built before this change do not understand `S2cKick`
   and reconnect automatically after any close; letting them take over would bounce the
   account back and forth.
5. Current clients map `S2cKick` to `SessionEvent::Kicked`: back to the login screen with the
   reason, **no automatic reconnect**.
6. Character selection, 托管 (offline trust) reclaim and the 2-second release grace are
   unchanged. Reclaiming a 托管 character now also republishes friend presence.

## 4. Text navigation (phase 3)

- **Lists from data the client already has**: the map list from the typed map catalogue the
  client loads for the current map and its portals (`S2cEnterMap`, map resources over the game
  transport); NPCs on the map from the typed NPC search projection
  (`xlqy_core::npc_search`, today the 查找NPC window) and task NPC links
  (`xlqy_core::task_npc_links`); areas = named portal/area entries of the map resource.
- **Auto-path**: the shared planner requests a path with the in-band
  `C2sPathRequest` (`S2cPathResponse` over the same WebSocket — the HTTP `/path`
  route is for tools and is not used by the page) and then walks it with the same
  `Move`/`Run` command stream and server-side checkpoint validation as the desktop 寻路.
  Cross-map routes chain portals.
- The planner and walker live in the Bevy binary today (`client/src/movement_sync/`) and move
  down into `core`/`app` first (list in [architecture §3](architecture.md#3-what-moves-down)).
- Text output: 「正在前往 药店老板 …」, 「已到达 …」, 「无法到达 …」, 「前往 … 被打断」,
  「已进入 <map>」, and a 停止 button.
- Built (2026-11-17): the map NPC list and obstacle grid come from a slim per-map
  `WebMapNavDigest` (FlatBuffers) compiled at build time from the graphical client's typed map
  frames and served as a static, content-hashed `nav/<hash>.fbs`; the game server still never
  serves maps. Cross-map routes are one hop per
  choice until a portal graph exists.

## 5. 挂机 from the web (phase 4)

The 仙侣助手 already runs on the server (`assistant` runtime, `S2cAssistantSnapshot`,
`C2sAssistantStart/Stop`, `C2sAssistantUpdateConfig`). The web shows it as text:

- status (运行中 / 已停止 + reason), statistics (时长, 击杀, 经验, 金钱, 拾取) from the shared
  statistics projection;
- 开始挂机 / 停止挂机 buttons; the configuration as plain forms (activities as checkboxes,
  skill slots as selects, medicine thresholds as number inputs) using the same typed config
  editor (`xlqy_core::assistant::window`) and validation as the desktop.

## 6. Screens and wireframes (React + Mantine, W7)

Mobile first (375 px), one column; from 48em the bottom tabs become a left sidebar.

```
登录 / 注册                    选择角色                      In world (every tab)
──────────────────────        ──────────────────────        ┌──────────────────────────────┐
仙侣奇缘2 · 网页版              选择角色 · 账号 xxx             │社交乙 90级 ●网页端在线   182ms│ sticky status bar
[ 登录 | 注册新账号 ]           (•) 社交乙 · 90级 武士男        │生命 ████████ 5210/5210        │
账号 [__________]              ( ) 小号 · 12级 道士女          │内力 ██████   2013/2013        │
密码 [__________]   (注册: 确认密码)  [ 进入游戏 ]             │📍杭州城   🪙10000   未挂机     │
[x] 记住账号                    [ 创建角色 ] [ 返回登录 ]       │┌ 正在前往 张三元 …   [停止] ┐│ navigation progress
[ 登录 ] / [ 注册并登录 ]                                      │└ 路线：杭州城 → 天目山 ▒▒▒ ┘│ (while walking, +6 s)
状态 / 您的帐号已在别处登录                                    ├──────────────────────────────┤
                                                              │  tab panel                   │
创建角色: 门派 cards, 性别, 角色名称 (bytes), 将创建：道士女     ├──────────────────────────────┤
                                                              │人物 背包 导航 社交 助手 聊天 │ fixed bottom tabs
                                                              └──────────────────────────────┘
```

| Tab | Content |
|---|---|
| 人物 | profile, 装备 grid (tap → 卸下), 属性 table, 加点 (confirmed), 退出 (confirmed) |
| 背包 | 背包 / 仓库 segments as icon tiles; tap → **item drawer** with the shared 物品说明 lines and 使用 (confirm) / 装备 / 出售 (confirm, shop open) / 存入 (仓库 open) / 放入交易 / 移动 / 拆分 / 丢弃 (confirm); 仓库（已打开） card with 存钱/取钱/关闭仓库 |
| 导航 | 附近NPC (对话), 传送点, 本地图NPC (search, first 10 + 显示全部), 其他地图 (native select) with 前往 / 前往并对话 |
| 社交 | pending requests, then 好友 / 队伍 / 帮派 / 交易 / 附近 (leave/kick/transfer/delete/trade confirm ask first) |
| 助手 | 仙侣助手 status, 开始/停止挂机, statistics; 挂机设置 pages 挂机内容 / 基本 / 吃药 / 技能 / 目标过滤 / 打坐·逃跑·效率 / 自动聊天 with a sticky 保存设置 / 放弃更改 (confirmed) bar |
| 聊天 | log (私聊/系统 coloured), sticky composer (频道, 对方, 内容) |
| 日志 | category chips (全部 战斗 掉落 物品 强化 交易 任务 升级 死亡 金钱 系统), entries newest first (item icon or a category dot, the server's line, `月-日 时:分:秒 · 分类`), older pages on scroll + 加载更多, 「没有更早的日志了（只保留最近1000条）」 (§12) |

Pop-ups: NPC 对话 modal (text, choice buttons, 继续 / 输入 / 取消 / 结束对话), 商店 modal (购买 with quantity, 出售 from the bag, confirmed), invitation modal (好友/组队/入队申请/帮派/入帮申请/交易: 同意 / 拒绝 / 稍后). Toasts: facade notices, server results (帮派, 交易, 挂机设置), arrivals, 私聊 and 系统 lines, kicks.

## 7. Icons

Unchanged from the accepted decision D9: the facade projects `icon_id` (16 hex from
`item-visual/<id>`); the page loads `/icons/i/<id>.png` lazily; missing ids or failed loads show
the item name's first character. The build copies `assets/items/*.png` into `dist/icons/i/`.

## 8. Security and ops

- No JSON anywhere on the wire or in `dist/` (build gate `scripts/no-json-gate.mjs`, ESLint
  bans on `JSON.parse`, `.json()`, `fetch`, `innerHTML`). Text frames close the socket (1003).
- CSP: `script-src 'self' 'wasm-unsafe-eval'` (the facade is WebAssembly), `connect-src`
  limited to the game WebSocket.
- User text is rendered as React text nodes only.
- CSP stays strict (`style-src 'self'`, no `'unsafe-inline'`, no `style-src-attr`): Mantine CSS ships as
  files (only the used components' CSS), `MantineProvider` runs with `withCssVariables={false}` and
  `withGlobalClasses={false}` (the default variables come from `default-css-variables.css`), Modal/Drawer
  use `removeScrollProps.removeScrollBar=false` (react-remove-scroll-bar would inject a `<style>`; the
  page overflow is locked from `app.css`), and no Mantine component that emits `<style>` (AppShell,
  responsive style props, SimpleGrid/Grid) is used. Component variables are set through the CSSOM,
  which `style-src` does not block. The smoke scripts assert zero `securitypolicyviolation` events.
- Downloads: JS ≈160 KiB gzip (React, Mantine, app + facade glue; vendor chunks cached), CSS ≈16 KiB
  gzip, facade WASM ≈380 KiB gzip; item icons lazily (~1–4 KB each); the current map's navigation
  file `nav/<hash>.fbs` (friendly NPC table + obstacle bits, avg 263 B / max 6.7 KB gzip) once per map,
  cached immutable. No map images.
- Server load: a web session is a normal session (same cost as a desktop session).

## 9. Testing (summary)

Server unit tests (takeover, presence projections, codec), `production_e2e` web tests (web
login enters the world; desktop→web→desktop takeover updates the friend indicator; legacy
clients cannot take over), facade native tests, TypeScript tests (driver, view model, real WASM
in Node), WASM size budget, pwright smoke through the headless E2E Chromium. Detail:
[architecture §8](architecture.md#8-testing).

## 10. Superseded (old companion design, kept for reference only)

The earlier same-day design proposed a **companion session**: `C2sCompanionLogin`/resume tokens,
a detached no-map host task, an owner inbox, `S2cCompanionView/Delta`, a web allow-list and
separate idle mechanics, with a hand-written TypeScript wire layer. **All of that is
superseded** by the normal-client design above and will not be built. The P0 TypeScript
FlatBuffers bindings, golden fixtures and spike session were removed from `web-companion/`
in phase 1; the flatc-rs `--ts` improvements made for them stay in `flatbuffers-rs/`.

## 11. Phased plan

| Phase | Content | Estimate |
|---|---|---|
| 1 ✅ | `ClientKind` protocol + takeover + presence; `web-facade` crate (login, characters, enter world, sheet/bag/warehouse/friends projection); plain web page; tests | done (2026-11-17) |
| 2 | Item actions (use/equip/unequip/move/split/sort/drop), 加点, shops (NPC dialogue → shop), warehouse at the 客栈 NPC | 6–8 d |
| 3 | Move-down of movement/path planning; text navigation (maps/NPCs/areas, 前往/停止); quests and NPC dialogue | 8–12 d |
| 4 | 挂机 (assistant control, config forms, statistics) | 4–6 d |
| 5 | Chat, friends, guild, team, trade; guild/team presence lines | 6–8 d |
| 6 | Hardening: reconnect UX, mobile layout pass, accessibility, Pages deploy at m.example.com, monitoring | 3–4 d |

≈ 27–38 working days after phase 1. Task list: [tasks.md](tasks.md).

## 12. 日志 — per-character event log (2026-11-18, W8)

**What.** The server keeps the newest **1,000** entries per character. Each entry has a timestamp,
a category (战斗/掉落/物品/强化/交易/任务/升级/死亡/金钱/系统), a kind, a short Chinese line built
by the server from typed fields, and the typed fields themselves (subject = monster/item/quest/pet,
item template id when known, counterpart = trade partner or previous item name, map, quantity,
amount, gold delta, before→after level/star/tier). The line is derived on encode, so storage keeps
only typed fields (short serde keys, ≈60–120 B per entry).

**Where it is recorded (server, `server/src/player_log/`).** Explicit hooks append inside the same
transaction as the event (a rolled-back command rolls its entries back; a committed one persists
them with the player save):

| Event | Hook | Entry |
|---|---|---|
| Monster kill (manual, skill, pet/summon, 仙侣助手) | `combat::process_player_npc_damage` (actor) and `session::advance_combat_reward` (other contributors), only with `kill_credit` | 战斗 「击败了X，经验+N」 |
| Floor pickup (manual and 挂机) | `C2sPickup` accept | 掉落 「拾取了X×n」 |
| Shop buy / sell (金钱 or 元宝, also the assistant's 补给) | `BuyItem` / `SellItem` accept | 交易 「购买了X×n，花费P金钱」 |
| Player trade | `direct_trade::exchange` (both sides) | 交易 per item 「从A处交易获得X」/「交易给A：X」 and 「与A交易，金钱±G」 |
| 强化 (EnhanceItem, success or failure) | `task_ir` EnhanceItem host | 强化 「强化X成功：s星→t星，花费G金钱」 |
| 欧冶子 one-step upgrade | `session::equipment_upgrade` confirm | 强化 「装备升级：A→B」 |
| Other item gains (quest/NPC rewards, crafting, grants, vending purchases) | the committed item-receipt drain (`assistant_statistics::receipts`) and the per-iteration scan; receipts already covered by a pickup/shop entry are skipped by a process-local receipt watermark | 物品 「获得了X×n」 |
| Items handed to an NPC / taken by a quest script (`TakeItem`, bag or quick bar) | `task_ir` TakeItem host, once per take that removed items (0-count takes log nothing) | 物品 `ItemLost` 「交出了X×n」 (a trade loss keeps 「交易给A：X」) |
| Death by a monster or a player | `session::advance_npc_hit` / `advance_pvp_hit` after the lethal hit (`player_log::killed_by`); the watch then skips its generic 死亡 entry for that death | 死亡 「在M被X击败」 / 「在M被玩家X击败」; killer in `counterpart`, kind in `before` (1 = monster, 2 = player, 0 = unknown) |

State that many paths change is diffed **once per loop iteration** (`PlayerLogWatch`, called from
`SessionLoopHooks::before_event`, and from the offline-trust loop): player level, pet level
(`equip[9]`), death without a known killer (「在M死亡」), quest accept/complete (task records on
`transition_seq` change), 挂机 start/stop (the stop line names the runtime's presented stop reason,
mirrored into `SourceReceiptContext.assistant_stop_reason` by the receipt-context refresh and kept in
`before` as the wire `AssistantStopReason`: 「停止挂机（仙侣助手）：用户停止」, same labels as
`core::assistant::runtime_text::stop_reason_label`; no reason → the plain line),
and **gold**: the net change minus what typed entries since the last check already explain, logged
when |Δ| ≥ 100 (repairs, fees, rewards).

**Storage.** `PlayerState.event_log` (`xlqy3_shared::player_log::PlayerEventLog`): a ring buffer
behind an `Arc` (copy-on-write, so the many whole-player clones stay cheap), serialized as
`{schema_version: 1, last_seq, entries}` inside the versioned player save. Player save version
**9 → 10**: v10 saves must carry `event_log`; older saves migrate to an empty log. Deserialization
fails closed on an unknown log version, > 1,000 entries, non-increasing sequences, unknown
category/kind names or unknown fields (the player load fails). Sequences are never reused.

**Network (FlatBuffers only).** `C2sPlayerLogRequest{before_seq, limit, category}` → one
`S2cPlayerLogPage{entries (newest first), request_before_seq, category, next_before_seq, retained,
throttled}`. `before_seq` 0 = newest; `limit` clamped to 1..=50 (0 = 30); `category` 0 = 全部.
Pages are answered on the transport loop from the connection-owned player (no world lock); a budget
of 20 requests per 10 s per connection answers floods with an empty `throttled` page. Committed new
entries are pushed once per loop iteration as `S2cPlayerLogAppend` (oldest first, at most 50; a
client that missed more pages for them). Both page and append frames are fbs-only frames: legacy
`S2cMsg` consumers skip them (`is_world_snapshot_frame`).

**Clients.** `xlqy_core::player_log::PlayerLog` holds the paging state (filter, entries newest
first, cursor, in-flight request, cap 1,000); `xlqy_wire::player_log` converts frames (outside
`S2cKind`: `decode_s2c` reports them as `Other`, so the graphical client ignores them); the facade
exposes `log_open()` / `log_more()` / `log_filter(category)` and `PlayView.log: LogView` (entries with
`at_secs`, category label, server line and item `icon_id` resolved by item name from the catalogue).
The web 日志 tab renders it in page flow (no inner scroller), loads older pages through an
`IntersectionObserver` sentinel with 加载更多 as the fallback. Desktop Bevy client (2026-11-19): `WindowId::PlayerLog` 「日志」, toggled with **J** (unused by the
source GameMain.cpp key table) or the console `toggle 日志`. It reuses the TopTen.cpp panel art
(`panel-top-ten`, window (160,160) 480×224, close button) with the band's baked 风云榜 glyphs covered by a
plain stretch of the same title band and 「日志」 drawn in the dot font; 11 category buttons in two columns
on the left, ten 14px rows (`MM-DD HH:MM` in UTC+8 + the server line, ellipsized) on the right with the
source `KmUiListBox` scrollbar. State is `core::player_log::PlayerLogWindow` in `UiModel` (shared
`PlayerLog` + first visible row); `UiEvent::PlayerLog(PlayerLogEvent)` drives filter/scroll and the
`Page`/`Append` frames; opening asks for the newest page once, scrolling within two screens of the oldest
loaded entry asks for the next page, live entries go on top (a scrolled list keeps its rows), a session
change resets it. Requests go out as `ServerAction::RequestPlayerLog` → `ClientCommand::RequestPlayerLog`
→ `C2sPlayerLogRequest`; native and browser transports hand `S2cKind::Other` 日志 frames to
`runtime::inbox::player_log` (malformed frames are dropped).

