# XLQY Web Client (网页端) — Tasks

Pending unless ticked. Estimates in working days for one developer. Decisions: [design §0](design.md#0-decisions).
The old companion task list (companion login/resume tokens, detached host, companion views,
separate idle mechanics) is **superseded** and removed.

## Phase 1 — normal-client login, presence, WASM facade (done 2026-11-17)

- [x] `ClientKind` enum; `C2sLogin.client_kind`; `online_client` on `FriendEntry`,
      `GuildMemberView`, `TeamMember`, `SnapChar` (append-only).
- [x] Server: client kind stored per session (`PlayerState.online_client`), projected to self,
      friends, guild and team; newer verified login takes over (`session/takeover/`), old
      session gets `S2cKick`; legacy clients keep the 「已经在线」 refusal.
- [x] Client: `core::online_presence`, `SessionEvent::Kicked` (no reconnect), wire decode of
      `S2cKick` and presence fields; graphical client sends `client_kind=Desktop`.
- [x] Move down `wire::session_link` (session events, catalogue hydration, baseline merge,
      `WorldStore`) from the Bevy native and web platforms.
- [x] `client/crates/web-facade`: sans-IO `WebClient`, frames, projections, wasm-bindgen
      `WebFacade`; native tests.
- [x] `web-companion/`: replace the P0 TS wire/goldens with the WASM facade; plain login,
      character select, in-world text home (sheet, equipment, bag, warehouse, friends,
      网页端在线), icons by id, Chinese UI; TS tests; wasm size budget; pwright smoke.
- [x] Graphical client UI: 客户端在线/网页端在线 next to team members and online guild members,
      friends as hover text + selected-row note (typed `presence` fields in `core::view`, 2026-11-17).

## Phase 1b — pre-game screens (done 2026-11-17)

- [x] 注册: `C2sRegister` (appended `client_kind`, so a web registration shows 网页端在线), same empty
      account/password check as the desktop (shared reducer), server messages (该帐号已经存在, …);
      a later reconnect logs in normally.
- [x] 创建角色: 门派 (释家/儒家/道家 with short text descriptions) and 性别 as radio lists, name with the
      shared 2–14 GBK-byte rule; GB2312 byte classes are checked by the server (「角色名称不合法」);
      success enters the world. `SourceArchetype::from_source_values` moved into `xlqy_app`.
- [x] Tests: facade `client/pregame_tests.rs`, TS `test/pregame.test.ts`, `production_e2e/web_register.rs`,
      `scripts/browser-register-smoke.sh` (pwright via the headless E2E Chromium).
- [ ] 删除角色: the desktop button is disabled and the server has no delete message; not offered.
- [x] React 19 + Mantine 9 rewrite of the page (2026-11-17, design W7): sticky status bar, bottom tabs /
      sidebar, confirm modals, item drawer, toasts, dialogue/shop/invitation pop-ups, navigation progress,
      注册 (password twice) and 创建角色 cards, all 挂机设置 pages as forms; JS/CSS gzip budget gate;
      strict CSP kept; component tests; three pwright smokes green.

## Phase 2 — items, shops, warehouse (core done 2026-11-17)

- [x] Facade events + bindings for item commands through `ServerAction` → `xlqy_app::ClientCommand`
      (shared validation): 使用 / 装备 / 卸下 / 丢弃 (whole stack, confirm).
- [x] Shop flow: NPC talk → `TaskPanel(Shop)` → `OpenShop` → `world.shop` → 购买 (row + 数量) / 出售
      (bag row, while the shop is open); `ShopResult` reasons as notices.
- [x] Warehouse at the 客栈 NPC (`TaskPanelKind::Store`): 存入 / 取出 only while the panel is open
      (first free slot); closes on map change or 关闭仓库.
- [x] 移动/拆分/整理, 加点, 仓库 存钱/取钱 (2026-11-17). 拆分 adds `ClientCommand::SplitItem` +
      `encode_split_item` (server `C2sSplitItem` already existed); E2E `production_e2e/web_inventory.rs`.
- [x] Item detail text: the original `KmItem::DrawHint` lines moved down to `core::item_hint`
      (Bevy tooltip maps tones to colours unchanged); web rows show them as `<details>`.

## Phase 3 — navigation, quests, dialogue (core done 2026-11-17)

- [x] Move down: interaction policy, run destination, snapshot policy → `core::navigation`; path-reply
      decision (`plan_path_reply`) and per-frame Run prediction (`advance_route_frame`, leash) shared
      by the Bevy walker (`movement_sync::apply_path_reply`, `walk_system`) and the new sans-IO
      `core::navigation::Navigator` used by the facade. Dialogue replies → `xlqy_app::dialogue_response`
      (Bevy `action_dispatch` switched).
- [x] Navigation lists: 附近NPC (live entities, 对话), 本地图NPC (typed map frame, now `nav/<hash>.fbs`
      from the static site, 查找NPC order; 前往 / 前往并对话), 传送点 (`world.portals`); 停止.
- [x] In-band `C2sPathRequest` planning, Run / per-waypoint Move / Stand with the 40 ms tick and leash,
      talk-range completion and blocked-NPC retry, rejection, portal trap → 已进入 <map>.
- [x] NPC dialogue: text, numbered choices, 继续 / 输入 / 取消 / 结束对话.
- [x] 传送点 showed 0: the server never fills `SnapPortal` and the typed map frames carry no trap
      table, so `world.portals` is always empty. The facade build compiles the source transition
      traps (`data/maps/interactions/catalogue.json`, build input only) into a static table;
      `core::navigation::portal_route::PortalGraph` plans fewest-hop unconditional portal chains.
      其他地图: browse a map's NPC table, 前往 walks portal by portal (replanned after every map
      change) and finishes with the NPC walk/talk (2026-11-17).
- [x] Server-side portal markers (2026-11-17): `SourcePortalCatalogue::portal_markers` (centres of the
      plain transition-trap quads, same data as the web table) fill the login `SnapPortal` list and the
      new appended `S2cEnterMap.portals: [MapPortalView]`, so the graphical client's 「传送 · X」 markers
      follow every map change (`wire::lobby_link::enter_map_portals`). The web 传送点 list uses the
      server markers when present and keeps the static table for older servers, the 需条件 note and
      the cross-map planner.
- [x] Portal walk cosmetic: a rejected checkpoint while walking into a portal is held for
      `PORTAL_ENTRY_GRACE_MS` (3 s, status 「正在进入 X …」); the map change drops it, otherwise it is
      shown as 「前往 X 被打断」.
- [ ] Named areas (no typed area table yet); quest log + task NPC links (`task_npc_links`). 1.5 d
- [ ] Graphical Walker state itself (retarget-in-run, server motion, jump) still in `client/src`. 2 d

## Phase 4 — 挂机 (partly done 2026-11-17)

- [x] Status (phase/stop reason text moved to `core::assistant::runtime_text`, Bevy labels delegate),
      statistics (时长/击杀/经验/死亡/拾取), 开始挂机 / 停止挂机 with the server revisions
      (`encode_assistant_start/stop`); 前往 refused while running.
- [x] `AssistantConfigEditor` moved to `xlqy_wire::assistant_editor` (Bevy unchanged; desktop
      config-file import stays in `client/src/assistant/config_import`). Web 挂机设置 forms:
      activities, basic switches, 自动吃药 rows, 打坐/逃跑 master, attack/support skill slots,
      保存 (`encode_save` → `C2sAssistantUpdateConfig`) / 重新载入 (2026-11-17).
- [x] Remaining 挂机设置 pages in the facade (2026-11-17, `game::AssistantPageEdit`, projection
      `AssistantConfigView.pages`): 目标过滤 name lists per activity + switch, old rules listed with
      清除此组旧规则 (BOSS/品质 rules only appear there, as on the desktop page), 自动打坐 rows,
      遇绿/蓝/紫/金怪逃跑, 效率保护 (switch + interval), 自动聊天 (switch, channel, interval, lines).
      Same editor and `C2sAssistantUpdateConfig` as the desktop. TS: `FacadePort` + `AssistantConfigActions`
      only; forms are left to the React rewrite.

## Phase 5 — social (partly done 2026-11-17)

- [x] Chat: channel select (世界/区域/附近/队伍/帮派/私聊 + 对方), typed `Chat` command, received lines
      labelled by the shared `chat_window_label` (+ 【系】/【GM】).
- [x] Friends (add/remove/accept, 私聊), team (create/invite/accept/application/leave/kick/transfer),
      guild (info, members, invitation/applications, notices, rank/title/kick/leave/transfer/donate —
      same actions as the desktop window, permissions enforced by the server), trade (request via
      附近玩家, accept, offer bag items, gold, 锁定/解锁/交易/取消), all with 客户端在线/网页端在线
      (2026-11-17). Two-tab browser smoke: `scripts/browser-social-smoke.sh`.

## 日志 — per-character event log (done 2026-11-18, design §12)

- [x] Protocol (append-only): `player_log.fbs` (`PlayerLogEntry`, `PlayerLogCategory`, `PlayerLogKind`,
      `C2sPlayerLogRequest`, `S2cPlayerLogPage`, `S2cPlayerLogAppend`), appended to `AnyC2s`/`AnyS2c`;
      page/append are fbs-only frames (`is_world_snapshot_frame`).
- [x] Storage: `PlayerState.event_log` ring buffer (1,000, `Arc` copy-on-write), schema 1 inside player
      save **v10** (v9 and older migrate to empty; v10 without the log, unknown log version, overfull or
      malformed logs fail closed).
- [x] Hooks: kills (actor + contributors, incl. 仙侣助手), pickups, shop buy/sell, player trade (both
      sides), 强化 success/failure, 欧冶子 upgrade, other committed item receipts; per-iteration watch for
      level/pet level, death, quest accept/complete, 挂机 start/stop, unexplained gold ≥ 100; offline
      trust records too. Pages on the transport loop (≤ 50, 20 req / 10 s, throttled page), live append.
- [x] Shared client: `core::player_log::PlayerLog`, `wire::player_log`; facade `log_open/log_more/log_filter`,
      `PlayView.log` (item icons by name). Web 日志 tab (7th tab): chips, newest first, time, icons,
      infinite scroll + 加载更多, in page flow (page still scrolls; smoke `browser-log-smoke.sh`).
- [x] Tests: shared/server units, `production_e2e/web_player_log.rs`, core/wire/facade, TS `ui_log.test.tsx`.
- [x] Desktop Bevy 日志 window (2026-11-19): `screen_ui/player_log` over `core::player_log::PlayerLogWindow`,
      **J** / `toggle 日志`, TopTen panel chrome, category buttons, scrollbar paging, live append (design §12).
- [x] Server gaps (2026-11-19): `TakeItem` handovers as 物品 「交出了X×n」; killer name and kind on 死亡
      (monster / player, watch skips the generic entry); 挂机 stop reason on 停止挂机.

## Phase 6 — hardening and launch (3–4 d)

- [ ] **Deferred:** game picture via a local render worker (not browser map images; mobile data) — later.
- [x] Mobile data (2026-11-17): the page fetched the full `S2cMapResource` per map (`maps/<md5>.fbs`,
      92 maps, 10.18 MB gzip in all, avg 111 KB, max 572 KB) only for NPC names and the obstacle grid.
      The facade build now compiles each frame into a slim `WebMapNavDigest` (new table in
      `map_resource.fbs`: obstacle bits + friendly NPC placements, first per name;
      `core::MapNavDigest`, `wire::{encode,decode}_map_nav_digest`, version 1, fail closed) named by
      content hash `nav/<16 hex>.fbs`: 24.2 KB gzip in all, avg 263 B, max 6.7 KB. The walk grid is
      still needed (path-reply step-in and blocked-NPC retry cells), as bits it is tiny. The full
      frames are no longer shipped; desktop unchanged. WASM +5.6 KB (verifier).
- [x] Static deploy headers (2026-11-17): `web-companion/public/_headers` (Pages): page revalidates;
      `/assets/*`, `/icons/i/*`, `/nav/*` are content-named → `max-age=31536000, immutable`. Icons
      (1145 × 36×36 PNG, 2.07 MB, median 1.75 KB, lazy) are already optimal (oxipng −0.05 %).
- [x] 结束对话 on a plain text node (2026-11-17): the server's Line capability accepts only Continue
      (source `KmTalk` ends when clicked through; a generic Close is refused), so the shared
      `xlqy_app::dialogue_response("endtalk")` on a Line now sends Continue — what the desktop sends
      when its panel is clicked; the End node clears `world.convo`. Text the server does not wait on
      closes locally (`WorldStore::dismiss_dialogue`). The page's hidden-node + 打开对话 banner
      workaround is removed. A Choice still has to be answered (server refuses Close there too).
- [ ] Latency in the status bar is an approximation (sent frame → next frame); a facade-exposed
      `C2sPing`/`S2cPong` RTT would be exact (fold into "merge facade reconnect/latency helpers").

- [ ] Reconnect UX, mobile layout pass, accessibility (labels, focus order, 200 % zoom).
- [ ] Merge facade reconnect/latency helpers into `app`.
- [x] Pages project `xlqy-web` at `m.example.com` (2026-11-18, build 28faecb82): origin in
      `XLQY_WEB_ORIGINS`; deploy = build `web-companion`, copy `dist/` plus
      `dist/deploy/xlqy_pages_deploy.py` and `scripts/deploy_web_pages.py` to build-host
      `~/xlqy-web-deploy/`, run `python3 deploy_web_pages.py --tree tree` there (credentials
      read in-process, redacted). Live check: register → 创建角色 → 网页端在线 on m.example.com.
- [ ] Monitoring, changelog, site link.
