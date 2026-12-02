# Parity audit: 登录、选角、系统界面 (login, character select/create, system UI)

Read-only audit, 2026-11-22. Nothing in the repository was edited.

**Sources**
- Original client: `original/GameClient/Src/*.cpp` (UTF-8). Paths below are abbreviated to the file name.
- Original servers: `LoginServer/Src/LoginMain.cpp`, `GameServer/Src/GameMain.cpp` (marked "GS"), `ChatServer/Src/ChatMain.cpp`, `DataServer/Src/DataMain.cpp`.
- Original data: `~/projects/xlqy/仙侣奇缘2/help.ini` (GBK).
- Remake: `xlqy-game/`. Paths below are relative to it.

**Prior review.** `docs/cpp-parity-code-review-2026-11-14.md` was removed from the working tree in commit fadcbb2a5. I read it from `fadcbb2a5^`. Its items S1–S11 are fixed and are not reported again: English errors, case-insensitive accounts, account character classes, name length counted in GBK bytes, duplicate-login refusal, auto reconnect, failed login clears the password, the version check, and the silent 4-character cap. These intentional changes are also not reported: removing the abuse/屏蔽词 filter, online accounts with free registration, 单机 mode, the new login background, the starter pack, English, bounded reconnect retries, the PING label decision, and the cross-client takeover (`server/crates/server/src/session/takeover/mod.rs:1-18`).

**Severity:** S1 blocks or breaks play · S2 wrong rules or missing info · S3 missing text or UI detail · S4 cosmetic.

---

## 1. Coverage table

| # | Behaviour / rule (original) | Original | Remake | Result |
|---|---|---|---|---|
| 1 | Title screen with 开始游戏 / 离开游戏, moving clouds, "当前版本：%s" | GameStart.cpp:32-87 | none: the client opens directly on login | SYS-18 |
| 2 | Region select and server list | RegionSelect.cpp, ServerSelect.cpp | none (single online server / 单机) | intentional n/a |
| 3 | Login panel at (237,187) 317x226; account and password fields at panel (106,60) and (106,97) | GameLogin.cpp:55-70 | `client/src/screen_ui/session/login.rs:39-46,92,119` | match |
| 4 | Account and password max length 30; password shown as `*` | GameLogin.cpp:61,67-68 | login.rs:100,127-128 (`char_limit(30)`, egui password) | match (glyph S4) |
| 5 | Buttons 确定 / 激活 / 取消 at (49/124/199,185) | GameLogin.cpp:72-85 | login.rs:53-82: 登录 / 注册 / 清空 at the same positions | intentional (registration); SYS-15 |
| 6 | Remember-account checkbox (no label); restores account on Show | GameLogin.cpp:87-90,136-137 | login.rs:146-180; `client/src/main.rs:502-504`; web `platform/web/mod.rs:77-85` | match (web); native stub, see §3 |
| 7 | Initial focus on the password if an account is remembered, else on the account | GameLogin.cpp:131-141 | no `request_focus` in login.rs | SYS-17 |
| 8 | Tab switches fields | GameLogin.cpp:108-109 | egui default focus traversal | not verified at runtime (§3) |
| 9 | Enter sends the login only when both fields are filled; otherwise nothing | GameLogin.cpp:111-112,118-127 | login.rs:85-87; `client/crates/app/src/session/update.rs:53-57` shows 请输入游戏账号和密码 | SYS-16 |
| 10 | IME closed on login | GameLogin.cpp:135 | login.rs:49-51 | match |
| 11 | "正在登录服务器，请稍等………" modal while connecting | GameLogin.cpp:125 | update.rs:60, shown on the wait screen login.rs:211-251 | text matches; not a MessageBox (SYS-07) |
| 12 | Login refusal shown in a MessageBox; OK returns to login | Main.cpp:342-346,31-34 | update.rs:92-103 sets inline status | SYS-07 |
| 13 | Connect failure "连接失败，这个服务器可能正在维护中，请选择连接其它的服务器。" | Main.cpp:540-542 | update.rs:10,268-274 "连接已断开，请重新登录" | SYS-14 |
| 14 | Account lower-cased, letters/digits/`.@#-_` only, refusal 你要登录的帐号不合法 | LoginMain.cpp:296-309,500-524 | `server/crates/server/src/db.rs:514-542`; session.rs:2431-2435 | match |
| 15 | Wrong password 你要登录的帐号密码有误 | LoginMain.cpp:353-358 | session.rs:2450-2453 | match |
| 16 | Client version check 客户端版本已经过期，请更新客户端 | GS:1189-1198 | session.rs:2405-2409 | match |
| 17 | Account already online 您要登录的帐号已经在线 | GS:1213-1217 | session.rs:2436-2444 (takeover by design) | intentional |
| 18 | IP block, account lock, GM login, maintenance and full-server refusals | LoginMain.cpp:299-386; GS:1144-1177 | none | n/a (operations; no such features) |
| 19 | Character select layout: panel (630,223), 4 rows of 71 px, portrait (642,255+71i) | CharSelect.cpp:123,140-147,326 | character_select.rs:51-58,75 | match |
| 20 | Name at (645,258+71i), level "%d级" at (645,278+71i) | CharSelect.cpp:149-165,327-330 | character_select.rs:108-117 ("等级 N", centred at x=676) | SYS-20 |
| 21 | Unselected portraits dimmed (`m_Blend=2`), selected one opaque | CharSelect.cpp:342-350 | character_select.rs:100-107 gold outline | SYS-21 |
| 22 | Hero animated: standing loop, click plays the action and the voice `%03d.wav` | CharSelect.cpp:52-55,347-363,373-406 | character_select.rs:39-50 static standing frame 0 | SYS-22 |
| 23 | Clouds 云1/云2 drift | CharSelect.cpp:126-129,394-404 | none on the select screen | SYS-22 |
| 24 | Buttons 进入游戏 / 新建角色 / 删除角色 / 返回上步 at y=557 | CharSelect.cpp:173-191 | character_select.rs:134-178 | labels match; delete disabled (SYS-02) |
| 25 | 前页 / 后页 74x20 at (636,543),(700,543) | CharSelect.cpp:193-201 | character_select.rs:180-201: 上一页 / 下一页, 58 wide, disabled at the ends | SYS-19 |
| 26 | Enter enters the game; Tab cycles the selected row | CharSelect.cpp:204-217 | character_select.rs:63-67 (Enter only) | SYS-23 |
| 27 | "帐号剩余元宝：%d" at (1,1) | CharSelect.cpp:133-134,289-294 | none (元宝 is per character in the remake) | SYS-26 |
| 28 | Locked character: "角色已经被锁定，解锁日期为：%s", auto-unlocks when the date passes | CharSelect.cpp:224-230; GS:1337-1350 | no lock concept | SYS-31 (n/a, GM-only) |
| 29 | 新建角色 only below 4 characters; button stays enabled and is silent at 4 | CharSelect.cpp:24-37 | character_select.rs:148-157 greyed; update.rs:141-149 | SYS-24 (S4) |
| 30 | 删除角色: InputBox "输入删除角色名称：" max 18; name must match "要删除的角色名称输入错误"; server checks login/password/owner; soft delete; online character not deletable | CharSelect.cpp:39-43,296-312; GS:1575-1620; ChatMain.cpp:216-223,382-409 | button hard-disabled (character_select.rs:158-167); no C2s message (`schema/protocol/protocol.fbs` has no DeleteChar); lobby ignores other messages (session.rs:2348) | **SYS-02** |
| 31 | "正在读取角色数据，请稍等………" on enter | CharSelect.cpp:236 | update.rs:126 | match |
| 32 | Select failure stays on select | Main.cpp:387-391 | update.rs:104-112 | match (prior S2 fixed) |
| 33 | 返回上步 returns to login and clears the password | CharSelect.cpp:45-50; GameLogin.cpp:134 | update.rs:197-206 | match |
| 34 | Character list order = DB order (creation) | GS:1293-1306 | db.rs:735-736, local_sqlite.rs:254 ORDER BY name | SYS-25 |
| 35 | Create screen: archetype buttons 122x59 at (522/651, 344/414/484); order 武士男/女, 法师男/女, 道士男/女 | CharCreate.cpp:103-116 | character_create.rs:163-170; `client/crates/app/src/session/model.rs:36-61` | match |
| 36 | Selecting an archetype plays the action and voice; clicking the hero replays it; standing speed 4 ticks, action speed 2 ticks | CharCreate.cpp:22-56,155-185,248-263 | character_create.rs:71-139,221-235; character_animation.rs:3-5 | match |
| 37 | Clouds 云1 (+3) and 云2 (−3); 云3 initialised but never added to the list | CharCreate.cpp:87-91,265-276 | character_animation.rs:100-106 (two clouds) | match (云3 is an original no-op) |
| 38 | Label 姓名： at (180,566) | CharCreate.cpp:128-131 | absent | SYS-13 |
| 39 | Name edit max 14 bytes; <2 "角色名称太短", >14 "角色名称太长" | CharCreate.cpp:99-100,189-198 | update.rs:3-6,151-165 | match |
| 40 | Client byte-class check "角色名称包含非法字符" (digits, letters, bytes 0xA1-0xFE) | CharCreate.cpp:199-203,220-246 | absent on the client; server answers 角色名称不合法 (session.rs:1867-1872) | SYS-12 |
| 41 | Abuse list check "此角色名称不能创建" | CharCreate.cpp:204-208 | removed | intentional |
| 42 | Server: 2–16 bytes, GB2312 B0-F7/A1-FE minus D7FC, online / duplicate name | GS:1401-1470,20450-20491 | session.rs:1855-1898; db.rs:1406-1435 | match (order: SYS-32) |
| 43 | Enter = create, Esc = back | CharCreate.cpp:140-153 | character_create.rs:58-67 | match |
| 44 | Create success enters the game and runs the client script \talk\主角\新手帮助.txt | Main.cpp:393-399 | no caller of that script (only data in `data/dialogues/maps/主角/新手帮助.json`) | **SYS-05** |
| 45 | New character: 杭州城, 4 random spawn points, L1, base points 5/1/1, life/thew/mana 1000 | GS:6823-6862,100 | db.rs:57-63,1452-1527 | match (attributes: §3) |
| 46 | In-game Esc → ShowExit: cancel cont-action; clear the target (or "只有在站立状态下才能取消目标"); close all when >3 windows are open; else toggle the exit panel | GameMain.cpp:494-496,2726-2758 | `client/src/game_render/input/mod.rs:208-220` toggles the exit popup only | SYS-08 |
| 47 | Exit panel (318,180) 164x190: 系统选项 / 离线托管 / 退出游戏 / 返回游戏 | Exit.cpp:53-80 | `client/src/screen_ui/hud/popups.rs:329-393` | match |
| 48 | 离线托管 client pre-checks: level<20 "等级不到20级不能离线托管", no time "没有托管时间无法离线托管", both before the countdown | Exit.cpp:16-32 | server only, after the countdown (session.rs:11590-11596) | SYS-10, and SYS-01 |
| 49 | Server trust map check "当前地图不能离线托管" (PK mode ≥2 or 比武场) | GS:16239-16246 | session.rs:11597-11609 | match |
| 50 | Logout countdown: 6 s "%d秒后退出游戏……", skipped when PK=和平 or map PK=0 | GameMain.cpp:3542-3562 | `client/crates/core/src/pk_mode.rs:87-89,175-206,275-291` | match |
| 51 | "你取消了退出游戏" on a ground click, F1-F10 quick skill, or quick item | GameMain.cpp:649-650,2285-2286,2328-2329,3564-3571 | ground click only (pointer/mod.rs:98-101) | SYS-09 |
| 52 | 退出游戏 → logout → LeaveGame → back to the title screen | Exit.cpp:34-40; Main.cpp:436-443,530-538 | update.rs:255-266 → `CloseApp` (desktop quits) | SYS-11 |
| 53 | Closing the window in game runs BeginLogout (PK countdown) | Main.cpp:179-188 | `desktop/electron/main.js:361-380` closes at once; the server saves | SYS-34 |
| 54 | Disconnect in game: "服务器连接意外中断，正在进行断线重连……" → relogin → "断线重连成功……" (and "重新登录成功……") | GameMain.cpp:2440-2448; Main.cpp:320-324,375-378 | `client/crates/app/src/session/reconnect.rs` | match except SYS-28; since 2026-11-23 the in-game line reads 「连接中断，正在重连…」 on a small banner, retries forever (0.5 s backoff doubling to 10 s) and logs in with a server-issued resume token instead of the password |
| 55 | MessageBox (240,180) 317x157 with 确定/取消; Enter=OK, Esc=Cancel (both run the OK event via ShowMessage) | MessageBox.cpp; Title.cpp:26-32 | `client/src/screen_ui/guild/message_box.rs:1-180` | fixed 2026-11-20, verified (in game only) |
| 56 | InputBox (300,250) 201x109, 18-char edit, Enter/Esc | InputBox.cpp | `client/src/screen_ui/guild/modal.rs`; input/mod.rs:89-99 | fixed, verified |
| 57 | Help window H / 帮助 button; (150,160) 480x224; rows 界面说明/键盘说明/五行说明/更新公告 in colour 250,250,10; the first 3 open full-screen images and any click returns; index starts at 3 | GameHelp.cpp:21-79,106-131,144-153; GameMain.cpp:465-466; Status.cpp:149-152 | popups.rs:185-305; hotkeys.rs:78; `client/crates/core/src/model.rs:635` | match |
| 58 | Help tree: every help.ini section with its keys under the 4 rows; clicking a key shows its text | GameHelp.cpp:81-104,133-142; help.ini (22 sections) | absent; the right pane shows 7 hard-coded lines | **SYS-03** |
| 59 | 更新公告 shows update.ini | GameHelp.cpp:118-126 | shows the same hard-coded lines | SYS-06 |
| 60 | Mouse wheel / PageUp / PageDown rotate the facing; Scroll Lock saves a screenshot "%s 保存成功" | Main.cpp:450-452,697-711,772-787; GameMain.cpp PRIOR/NEXT | none found (no C2s facing message) | SYS-29 |
| 61 | SpcEdit (GM state editor), FileList (dev file browser), Ctrl+F12 debug menu, F12 tray | SpcEdit.cpp; FileList.cpp; Main.cpp:453-465 | none | n/a (developer/GM tools) |
| 62 | DataServer save gates (rollback refusal, 下线/托管/升级/定时保存) | DataMain.cpp:323-430; GS:12264-12274 | revisioned saves (db.rs:875, session.rs) | not player-visible; not compared further |

---

## 2. Findings

### S1

**SYS-01 · S1 · A refused 离线托管 logs the player out 8 s later**
- Original: the client refuses level<20 and no-托管时间 in the system log before anything is sent, and the panel only hides (Exit.cpp:16-28). The server's map refusal sends a message and keeps the link (GS:16244-16247).
- Remake: choosing 离线托管 always sends `TrustManage` and sets `pending_logout = OfflineTrust` (`client/src/main.rs:830-846`). The server refuses with a private system text and keeps the session open. Refusal paths: session.rs:11590-11596 (level, time), 11597-11609 (map), 11612-11613 (cursor), 11630 (save), 11673-11680 (trading). Nothing clears `pending_logout`. After `LOGOUT_TIMEOUT` (8 s, main.rs:510-527) `LogoutTimedOut` disconnects the client and returns it to the login screen (update.rs:216-222, 255-266). Every player under level 20 who tries 离线托管 is thrown out of the game. Not run live; this is traced from the code.
- Fix: (a) Add the Exit.cpp:19-28 checks on the client before the countdown, in `client/crates/core/src/reduce.rs:1381` / `pk_mode::begin_logout`, using the character's level and 托管时间. (b) Give the server a typed refusal, e.g. a `S2cTrustManageResult`, or reuse an ActionResult reason. When the client receives it, clear `pending_logout` (`client/crates/app/src/session/update.rs`, new event). (c) Do not start the logout deadline until the server acknowledges the request.

**状态：已修复（0e0079a07）**

### S2

**SYS-02 · S2 · 删除角色 does not exist**
- Original: 删除角色 opens InputBox "输入删除角色名称：" (max 18, IME on), CharSelect.cpp:39-43. A name that differs from the selected row gives "要删除的角色名称输入错误" (CharSelect.cpp:296-304). The client sends the name and the account password (CharSelect.cpp:305-311). The server checks, in order: "帐号没有登录", "帐号密码错误", "角色名不存在", "帐号名不对应" (GS:1575-1606). The chat server soft-deletes: it sets `删除=1` and stamps a date of now + 时间/18000 days; online characters are skipped (ChatMain.cpp:382-409). On success the client removes the row (CharSelect.cpp:282-287; that function leaves a hole, an original bug, n/a). Deleted names stay reserved, because the duplicate-name query still finds them (GS:1462-1467).
- Remake: the button is hard-disabled (`client/src/screen_ui/session/character_select.rs:158-167`, enabled=`false`). There is no DeleteChar message in `schema/protocol/protocol.fbs` or shared models, and `handle_authenticated_lobby` drops any other message (`server/crates/server/src/session.rs:2348-2351`). The web companion has no delete either (`web-companion/src/ui/characters/CharacterSelect.tsx`). With the 4-character cap (update.rs:141-149), a full account can never make a new character.
- Fix: add `C2sDeleteChar{name,password}` and `S2cDeleteCharResult` FlatBuffers. Add a lobby arm in `session.rs` `handle_authenticated_lobby` with the GS:1575-1606 checks and messages. Soft-delete through `db.rs` (the `deleted` flag already exists: `db.rs:762,823`; `local_sqlite.rs:254`), keep the name reserved, and refuse while the character is online or 托管. On the client, enable the button and open the InputBox modal (18 chars) with the name-match check, then remove the row on success (`client/crates/app/src/session/update.rs`, `character_select.rs`).

**状态：已修复（2026-12-01）**：新增 `C2sDeleteChar{name}` / `S2cDeleteCharResult`；角色选择的「删除角色」按原版弹出「输入删除角色名称：」（18 字节），名字不符显示「要删除的角色名称输入错误」；服务器软删除（`deleted=1`，名字保留，可用恢复队列找回）。决定：大厅已登录，不再发送密码；在线、离线托管、仍在帮派或已婚的角色不能删除（避免帮派、婚姻指向不存在的角色）。

**SYS-03 · S2 · The help window has no help.ini topics**
- Original: under the four fixed rows, the list holds every help.ini section as a tree node, with one child per key (GameHelp.cpp:81-104). Clicking a child shows that key's text, with `<color>` and `<BR>` (GameHelp.cpp:133-142). help.ini has 22 sections, each with several keys: 新手指南 (including 快捷键一览), NPC介绍, 情侣, 结婚, 镜花缘, 好友, 师徒, 飞升, 技能, 聊天, 组队, 战斗, 升级, 摆摊, 五行, 帮派, 坐骑, 宠物, 怒气, 召唤, 特色动作, 表情动作 (`~/projects/xlqy/仙侣奇缘2/help.ini`, 127 lines). The text pane is empty until a topic is chosen.
- Remake: only the 4 rows (`client/src/screen_ui/hud/popups.rs:21,272-305`). The right pane always shows 7 invented lines (popups.rs:307-326). No help.ini data exists in `data/` or `assets/`.
- Fix: export help.ini to a versioned declaration under `data/` (with i18n units), compiled into the client per the no-JSON-serving rule. Render it as a collapsible tree in the list column (18,49) 116x151 and a scrolling rich-text pane at (142,49) 321x150 with 14-px lines (`popups.rs` `draw_help`). Start with an empty pane.

**SYS-04 · S2 · The help pane lists wrong hotkeys**
- Original keys (help.ini 快捷键一览; GameMain.cpp:407-466): A 属性, E 物品, R 交易, T 任务, S 技能, L 生活, W 交互, D 队伍, F 好友, H 帮助, Z 打坐, X 自动奔跑, Q 坐骑, B 摆摊, M 地图, O 选项, Tab 小地图.
- Remake text (popups.rs:313-314): "C 属性 / I 背包 / K 技能 / Q 任务 / F 好友", "G 帮派 / T 组队 / M 地图 / J 日志 / O 设置". The remake's own bindings (`client/src/game_render/input/hotkeys.rs:86-104,151-165`) are C = minimap NPC toggle, I = nothing, K = assistant, Q = mount, G = cash shop, T = task, D = team, P = guild. Six of the listed keys are wrong for both the original and the remake.
- Fix: drop the hard-coded lines (SYS-03). If a summary stays, generate it from `WINDOW_KEYS` and `hotkeys.rs`.

**状态：已修复（0e0079a07）**（删除了编造的帮助文字；help.ini 主题树 SYS-03 未做）

**SYS-05 · S2 · The newcomer help script does not run after creation**
- Original: `RecvPlayerNewOk` enters the game, then loads and runs `\talk\主角\新手帮助.txt` `Main` on the client (Main.cpp:393-399). It is a dialogue explaining the hotkeys (A/E/R/S/Z/W/P/F/D/T/L/B/Tab/`/O/H), with a "do you want to learn more" choice.
- Remake: the script exists as data (`data/dialogues/maps/主角/新手帮助.json`; `data/tasks/task_ir.json`), but no server or client code starts it. A grep for `新手帮助` in `server/crates/server/src`, `client/src` and `client/crates/*/src` finds nothing. The server runs only the server-side `新人出生.txt` (session.rs:1900-1904).
- Fix: after `CreateCharResult{ok}` and the first world entry, open the 新手帮助 dialogue once. For example, the server can push its entry node from `create_authenticated_character` (session.rs:2209-2280) through the existing dialogue channel. Alternatively, the client starts it on the first `EnteredGame` that follows `CharacterCreateSucceeded` (update.rs:183-192, 207-210).

**状态：未做（推迟到单独的 PR）**：新角色第一次进入后自动打开的新手帮助对话会挡住约 30 个浏览器 E2E 的第一次 NPC 对话（它们都新建角色）。要先让这些 E2E 进入后关掉这段对话，再打开它。

### S3

**SYS-06 · S3 · 更新公告 shows nothing about updates.** Original: the 4th row loads `update.ini` into the text pane (GameHelp.cpp:118-126). Remake: it shows the same invented memo (popups.rs:307-326). Fix: show the remake changelog (`docs/changelog.md` compiled to a client declaration) or the original update.ini text.

**SYS-07 · S3 · Session screens use inline status text, not the 消息提示 MessageBox**
- Original: every session message goes through `GpTitle->ShowMessage` as a modal box with 确定 (Title.cpp:26-32). Examples: 正在登录服务器 (GameLogin.cpp:125), login refusal → OK returns to login (Main.cpp:342-346), 正在获取角色列表…… (Main.cpp:332), 角色名称太短/太长 (CharCreate.cpp:191,196), select/create failures (Main.cpp:387-405).
- Remake: plain text on the panel (login.rs:182-209; character_select.rs:203-221; character_create.rs:264-289) or on a dark strip (login.rs:211-251). The in-game MessageBox fixed on 2026-11-20 (`client/src/screen_ui/guild/message_box.rs`) is not used before entering the game.
- Fix: reuse `message_box::draw_modal` on the session screens for refusals and the "请稍等" waits. Enter/Esc closes it and returns to the right screen, as OnLoginFail does.

**SYS-08 · S3 · In-game Esc ignores the ShowExit rules.** Original GameMain.cpp:2726-2758, in order: (1) `CancelCont`; (2) a target while standing is cleared, and a target while not standing gives "只有在站立状态下才能取消目标"; (3) more than 3 visible windows, not counting the system log and small map, triggers `CloseAllWindow`; (4) otherwise toggle Exit. Remake: after the modal / carried / picked-skill checks it always toggles the exit popup (`client/src/game_render/input/mod.rs:208-220`). Fix: add steps 2 and 3 before the toggle, in `input/mod.rs` or a reducer event in `client/crates/core/src/reduce.rs`.

**状态：已修复（68dced2d2；`PkUiEvent::ShowExit` 按原版顺序：站立时清除目标、否则提示「只有在站立状态下才能取消目标」，有窗口或弹出菜单时全部关闭，否则开关退出面板；第 1 步取消特色动作无对应功能（不做表情动作））**

**SYS-09 · S3 · The exit countdown is not cancelled by F1–F10 or the quick-item keys.** Original: `UseQuickSkill` and `UseQuickItem` call `CancelLogout` (GameMain.cpp:2285-2286, 2328-2329). Remake: only a ground click cancels (`client/src/game_render/input/pointer/mod.rs:98-101`). Fix: send `PkUiEvent::CancelLogout` from the QuickSkill and QuickItem hotkey paths (`input/mod.rs`), and from the web facade equivalents.

**状态：已修复（841f5b26a；reducer `pk_mode::cancel_on` 早已让 F1–F10 与快捷物品取消退出倒计时，网页门面同走该 reducer，审计误判为未修；68dced2d2 补上原版的「第 11 格以后不取消」与测试）**

**SYS-10 · S3 · The 离线托管 level and time checks come after the 6-s countdown.** Original: refused immediately, before the countdown (Exit.cpp:19-28). Remake: refused by the server only when the countdown ends (session.rs:11590-11596). Fix: see SYS-01 (a).

**状态：已修复（0e0079a07）**

**SYS-11 · S3 · 退出游戏 quits the desktop app instead of returning to the title or login screen.** Original: after logout, `OnSocketClose` → `LeaveGame` shows the title screen; the player can log in again or pick another character (Main.cpp:436-443, 530-538). Remake: `LogoutKind::Quit` → `SessionEffect::CloseApp` (update.rs:255-266; Electron `desktop/electron/main.js:310-311`). On web it stays at login. Changing character on desktop means relaunching. Fix: return to the login screen; keep 离开游戏 / window close for quitting.

**状态：保留（决定）**：原版退出面板只有「系统选项 / 离线托管 / 退出游戏 / 返回游戏」（Exit.cpp:54-76），所以「退出游戏」之后回到标题。重制版另加了「返回登录」，「退出游戏」就按字面关闭程序，不改。

**SYS-12 · S3 · No client-side name character check.** Original: "角色名称包含非法字符" for any byte that is not a digit, a letter, or 0xA1-0xFE, so spaces and symbols count (CharCreate.cpp:199-203, 231-246). Remake: the client checks only the length, and also trims whitespace silently (update.rs:155-165). The server returns "角色名称不合法" after a round trip (session.rs:1867-1872). Fix: in `update.rs` `SubmitCharacterCreate`, GBK-encode the untrimmed name and apply the CharCreate.cpp byte rule with the original message before sending.

**状态：已修复（2026-12-01）**：按原版顺序检查（太短、太长、非法字符），不再悄悄去掉空格；ASCII 空格和符号显示「角色名称包含非法字符」，双字节字符仍由服务器检查。

**SYS-13 · S3 · The "姓名：" label is missing on the create screen.** Original: label at (180,566) 36x13 (CharCreate.cpp:128-131). Remake: the frame and edit box are drawn but there is no label (character_create.rs:148-155, 237-262). Fix: paint `tr!("姓名：")` at (180,566) in `character_create.rs`.

**状态：已修复（2026-12-01）**：在 (180,566) 画出「姓名：」。

**SYS-14 · S3 · Connect-failure wording.** Original: "连接失败，这个服务器可能正在维护中，请选择连接其它的服务器。" (Main.cpp:540-542). Remake: a failed first connect goes `ConnectionInterrupted` → `lose_connection` → "连接已断开，请重新登录" (reconnect.rs:32-39; update.rs:10, 268-274). Fix: when `screen == Connecting` and not reconnecting, show the original text. "请选择连接其它的服务器" could become "请稍后再试", recorded as a decision.

**状态：已修复（2026-12-01）**：登录时连接失败显示「连接失败，这个服务器可能正在维护中，请稍后再试。」（重制版只有一个服务器，所以「请选择连接其它的服务器」改为「请稍后再试」）。

**SYS-29 · S3 · Facing rotation and screenshot keys are missing.** Original: mouse wheel (standing or sitting) and PageUp/PageDown rotate the character and send `SendSpcDir` (Main.cpp:772-787; GameMain.cpp VK_PRIOR/VK_NEXT). Scroll Lock saves `\Snap\yy-mm-dd hh-nn-ss.jpg` and logs "%s 保存成功" (Main.cpp:450-452, 697-711). help.ini 快捷键一览 documents both. Remake: no rotate input and no facing message in `schema/protocol`; no screenshot key. Fix: add `C2sSpcDir` plus a broadcast, a wheel/PageUp/PageDown handler in `client/src/game_render/input/`, and a Scroll Lock canvas capture in Electron. This may overlap the hotkey auditor.

**状态：不做（决定）**：用户 2026-11-22 决定不加 PageUp/PageDown 转向；截图用系统自带的截图功能。

### S4

- **SYS-15 · Login button labels.** 确定 → 登录, 激活 → 注册, 取消 → 清空 (login.rs:53-82 vs GameLogin.cpp:74-84). Registration is intentional; 确定 could stay 确定.
- **SYS-16 · Extra empty-field message.** Enter or the button with an empty field shows "请输入游戏账号和密码" (update.rs:54-57). The original silently ignores it (GameLogin.cpp:120). The default status "测试版：首次登录会自动注册账号" (login.rs:183-185) is remake text.
- **SYS-17 · No initial focus.** The original focuses the password when an account is remembered, else the account (GameLogin.cpp:131-141). The remake focuses nothing. Fix: `request_focus` on first show in `login.rs`.
- **SYS-18 · No title screen.** The original has 开始游戏 / 离开游戏 buttons, the version line "当前版本：%s" at (3,2), and drifting clouds (GameStart.cpp:32-87). The remake has no version text on any session screen and no clouds on login.
- **SYS-19 · Page buttons.** 前页/后页 74x20, always enabled (CharSelect.cpp:193-201) vs 上一页/下一页 58x20, disabled at the ends (character_select.rs:180-201).
- **SYS-20 · Row text.** "%d级" left at (645,258/278) (CharSelect.cpp:149-165, 329) vs "等级 N" centred at x=676 (character_select.rs:108-117).
- **SYS-21 · Selection highlight.** Dimmed unselected portraits (`m_Blend=2`) in CharSelect.cpp:342-350 and CharCreate.cpp:161-168 vs a gold outline in the remake (character_select.rs:100-107; character_create.rs:197-204).
- **SYS-22 · Select screen hero and clouds.** The original hero is animated, and a click plays the action with its voice; clouds drift (CharSelect.cpp:52-55, 126-129, 347-406). The remake shows a static standing frame (character_select.rs:39-50; `assets.rs` `hero()` = frame 0) and no clouds. The create screen already has both (`character_animation.rs`), so reuse them.
- **SYS-23 · Tab on select.** Tab cycles the selected row (CharSelect.cpp:211-215; its index arithmetic mixes page and global index, an original bug, n/a). The remake has no Tab.
- **SYS-24 · 新建角色 at 4 characters.** Greyed out in the remake (character_select.rs:154) vs enabled and silent in the original. The remake also adds texts not in the original: "尚未创建角色，请选择“新建角色”" and "角色数据错误" (character_select.rs:98, 204-211).
- **SYS-25 · List order.** Sorted by name (db.rs:735-736; local_sqlite.rs:254) vs DB / creation order (GS:1293-1306). Fix: order by creation time.
- **SYS-26 · No 元宝 line on select.** "帐号剩余元宝：%d" is missing (CharSelect.cpp:289-294). 元宝 is per character in the remake (`item_gold`), so either show the selected character's 元宝 or record it as n/a.
- **SYS-27 · Create screen resets on reopen.** It resets the archetype and the name (update.rs:141-149); the original keeps both (CharCreate.cpp has no reset in Show).
- **SYS-28 · Reconnect details.** "重新登录成功……" (Main.cpp:323) is never shown. A disconnect while on the select screen goes to login (update.rs:268-274), while the original attempts a relogin, because `m_Login` is true after LoginOk (Main.cpp:319, 531-535). The original then appends the list twice, an original bug, n/a.
- **SYS-30 · Extra trade refusal.** "交易进行中，不能离线托管。" (session.rs:11673-11680) is not original. The original cancels the trade and proceeds (GameMain.cpp:1670-1677).
- **SYS-31 · No locked-character state.** There is no 锁定/解锁日期 display (CharSelect.cpp:224-230; GS:1337-1350). It is GM-only, n/a unless a lock feature is added.
- **SYS-32 · Server name-check order.** The remake checks length then character class (session.rs:1855-1873); the original checks abuse, class, then length (GS:1430-1453). It only matters for names that fail both checks.
- **SYS-33 · Missing-character text.** "角色不存在或不属于此帐号" (session.rs:2316-2319) is remake text. The original path ends in chat server "角色不存在" (ChatMain.cpp:425-429).
- **SYS-34 · Window close in game.** Closing the desktop window skips the PK-mode countdown (`desktop/electron/main.js:361-380` vs Main.cpp:179-188).
- **SYS-35 · Create background.** The create screen uses `assets/ui/character-creation/background-generated-v3.png` (`assets.rs:27-33`); the original uses 人物创建.jpg / 人物选择.jpg (CharCreate.cpp:75-79). The user exempted only the login background; the memory note says "ship original art only". Confirm whether this is intended. The file is currently modified in the working tree by another session.

### Original bugs (neither copied nor fixed, n/a)
- `DeletePlayer` blanks `m_Info[m_Delete]` and decrements the count without compacting, which leaves a hole (CharSelect.cpp:282-287).
- Tab cycling indexes `m_Info[m_Page*4+m_Select]` with a page-local counter (CharSelect.cpp:211-215).
- `m_Cloud[2]` is initialised but never added to the draw list on the select and create screens (CharSelect.cpp:130; CharCreate.cpp:91). The remake correctly draws two clouds.
- A relogin while on the select screen appends the character list again (Main.cpp:319-339 with GS:1300-1306).
- `KmMessageBox` Esc runs the OK event, because ShowMessage assigns it to both buttons (Title.cpp:29-30). This was already handled in the 2026-11-20 popup fix.

---

## 3. Could not verify

- **Runtime keyboard behaviour on the login screen.** Whether egui's default Tab traversal moves account ↔ password and stops there. Whether IME opens on the create-name field: the original calls `GmOpenIME` (CharSelect.cpp:35), and the remake has no explicit call in `character_create.rs`. No app was run, by user rule.
- **SYS-01 live.** The 8-s forced logout is derived from the code (`main.rs:510-527`, `update.rs:216-222`, session.rs refusal paths) and was not reproduced.
- **Remembered account on native builds.** `client/src/platform/native/mod.rs:195-199` is a stub that always returns None. Electron runs the WASM build, so the web path (`platform/web/mod.rs:77-85`) should apply, but this was not confirmed.
- **Starting attributes per profession.** The original reads 力量/敏捷/体质/精神 from `m_IniFile` sections 释家/儒家/道家 (GS:6845-6850). The deployed `Usr/GameServer/GameServer.ini` has no such sections, and `CONFIG_FILE` was not found, so I could not check the remake's (30,20,30,10) / (10,10,10,30) / (10,15,20,20) (db.rs:1452-1456).
- **Whether help.ini is fully represented.** I read the 22 section headers and the first ~14 sections in full; the per-key text of the later sections (五行 to 表情动作) was not compared, because the remake has none of it (SYS-03).
- **update.ini content.** Not found in the extracted client folder, so the original 更新公告 text is unknown.
- **Web-companion session parity.** Reviewed only for deletion and name limits (`web-companion/src/ui/characters/*.tsx`, `ui/login/LoginScreen.tsx`). It is a deliberately different React UI and was not compared screen by screen.
- **Whether the remake's server closes the connection promptly on `Quit`** in every state (trade, cursor item). The client relies on it; `LOGOUT_TIMEOUT` covers the failure.

---

## 4. Counts

- **By severity:** S1 = 1 · S2 = 4 · S3 = 10 · S4 = 20 · 35 findings in total.
  - S1: SYS-01.
  - S2: SYS-02, 03, 04, 05.
  - S3: SYS-06 to SYS-14 and SYS-29.
  - S4: SYS-15 to SYS-28 and SYS-30 to SYS-35, except SYS-29.
- **Not counted:** 5 original bugs marked n/a, and the intentional or not-applicable items in the coverage table.
