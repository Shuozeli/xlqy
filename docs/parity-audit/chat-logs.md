# Parity audit: 聊天、日志、表情与排行 (chat, logs, emotes, rankings)

Read-only audit, 2026-11-22. Original = `~/projects/xlqy/xlqy2` (abbreviated `GC/` = `GameClient/Src`, `GS/` = `GameServer/Src/GameMain.cpp`, `B2/` = `blade2/src`).
Remake = `xlqy-game/` working tree (abbrev. `srv/` = `server/crates/server/src`, `core/` = `client/crates/core/src`, `cli/` = `client/src`, `web/` = `web-companion/src`).

Previously reported or decided (not re-reported as new):
- `docs/cpp-parity-code-review-2026-11-14.md` (removed from tree in fadcbb2a5; read from `fadcbb2a5^`):
  - U4, the GBK byte chat length, is now fixed (`cli/screen_ui/hud/chat/input.rs:158-186`).
  - U5 (Alt+7, the 2 s interval, the 60 s repeat check, reopening a muted channel) is now fixed (`core/reduce.rs:1204-1217,1489-1547`).
  - The **chat emote palette removal** (`Emote.cpp`, `#XX` images, the emote button) was a user decision, so it is n/a.
  - The **sensitive-word filter removal** was a user decision, so it is n/a.
- `ChatServer` (`ChatServer/Src/ChatMain.cpp`) has no chat at all. It is the character-data and GM-control server (读取角色/删除角色/重载设定/停机维护, lines 196-281). Nothing in it is player-visible for this area.

## Coverage table

| Original unit | Player-visible behaviours checked | Remake location | Result |
|---|---|---|---|
| `Status.cpp` chat bar (NameBox/ChatBox, 删/色/频道/表情/回车 buttons, 公区近队帮私 buttons, hints) | 18 | `cli/screen_ui/hud/chat/{controls,input,modal}.rs`, `core/reduce.rs:1204-1331` | mostly OK; CHAT-04, 05, 14, 21 |
| `Status.cpp` `SendChatText`/`CheckText`/`ParseCommand` client rules | 12 | `core/reduce.rs:1286-1316,1505-1570` | CHAT-06, 07, 08, 12 |
| `Status.cpp` `SetChannel` (left/right click, Alt+1..7, log lines) | 6 | `core/reduce.rs:1204-1232,1489-1500` | CHAT-08, 19 |
| `Channel.cpp` channel-switch menu | 5 | `cli/screen_ui/hud/chat/menus/channel.rs` | CHAT-14, 19 |
| `ChatMenu.cpp` (Ctrl+right-click sender: 私聊/好友/屏蔽/组队) | 4 | `core/chat_player_menu/*`, `cli/screen_ui/hud/chat/log.rs:55-98` | CHAT-22 |
| `ChatLog.cpp` (window, scroll, Ctrl-click, `ChatText`, `GetEmote`, 1000 lines, overhead) | 16 | `cli/screen_ui/hud/chat/log.rs`, `core/chat_route.rs`, `client/crates/wire/src/decode.rs:5661-5671`, `cli/game_render/actors/chat_bubble.rs` | CHAT-02, 03, 09, 11, 13, 17, 18, 20, 24 |
| `ChatBoxLog.cpp` / `NameBoxLog.cpp` (right-click history lists) | 5 | `cli/screen_ui/hud/chat/history.rs` | OK (CHAT-25 cosmetic) |
| `SystemLog.cpp` (【系】 feed, 1000 lines, resize) | 6 | `cli/screen_ui/hud/chat/log.rs:159-259` | CHAT-10, 11, 16, 17 |
| `Emote.cpp` (6x5 face palette) | — | removed by user decision | n/a |
| `EmoteMenu.cpp` (Alt+right-click player: 7 emote actions) + `emote.ini` `/cmd` text emotes | 10 | absent | CHAT-02 |
| `ColorMenu.cpp` (28 colours, per-channel, saved) | 5 | `cli/screen_ui/hud/chat/menus/color.rs`, `core/reduce.rs:1323-1330` | CHAT-15, 16 |
| `LeaveWordLog.cpp` + `GS` `RecvSaleWord`/`RecvSeeSaleWord`/`RecvDelSaleWord` | 10 | `cli/screen_ui/vending/messages.rs`, `srv/vending.rs:44-78` | CHAT-12, 23 |
| `UserDataLog.cpp` + `GS` `SeeFriend` (7268) | 11 | `cli/screen_ui/social/view.rs:729-790`, `srv/session.rs:20508-20565` | CHAT-26, 27 |
| `TopTen.cpp` + `GS` `SendTopTen`/`QueryTopTen`/`AddPlayerTopTen`/`AddGroupTopTen` | 14 | `core/ranking/*`, `cli/screen_ui/ranking/*`, `srv/ranking.rs`, `srv/session.rs:12924-12945` | CHAT-28, 29 (rest OK) |
| `State.cpp`/`SeeState.cpp` 全区第N名 (Top1000) | 2 | `cli/screen_ui/character/model.rs:44-48` | CHAT-28 |
| `GS` `RecvChat` + per-channel handlers (3343-3540) | 22 | `srv/world_chat.rs`, `srv/session.rs:18277-18306,11506-11576`, `srv/world.rs:3775-3870` | OK except CHAT-01, 06, 07 |
| `GS` GM chat/announcements (`SendGmMessage` 17638, `SendGmChat` 17648, `/message`, `/say`, ForbidPlayer 7533) | 5 | `srv/session/operations.rs` (new `/运营` set only) | CHAT-30 |
| Web companion chat | 6 | `web/ui/chat/ChatPanel.tsx`, `client/crates/web-facade/src/client/game_events.rs:43-58` | CHAT-06, 07 |
| Remake-only (no original): 日志 player log (`srv/player_log/`, `cli/screen_ui/player_log/`), tower ranking category 6 | — | — | out of parity scope |

Verified as matching (no finding):
- **World channel (server):**
  - 20级 gate, text "20级以下不能使用公聊频道" (`GS:3395`, `srv/world_chat.rs:31-33`).
  - 1-minute repeat check with the >50% same-bytes rule, history recorded before the fee (`GS:3410-3421`, `srv/world_chat.rs:44-49,93-106`).
  - 100 gold fee, "金钱不足，无法进行公聊" (`GS:3423-3437`, `srv/world_chat.rs:50-56`).
  - 公聊令牌 is not consumed.
  - One free line per 10 online minutes, spent before gold (`GS:12277`, `srv/session.rs:3887-3890`).
  - A gold update is sent after the fee (`srv/session.rs:18290-18299`).
- **Map channel:** 10级 gate and its text, the repeat rule, and the 区域 label.
- **Near channel:** strict rectangle (`GS:467-482`, `srv/world.rs:3807-3818`).
- **Team, guild, private:**
  - Team and guild have the 您还没有组队/您还没有帮派 texts.
  - Private refusals: 没有私聊对象, 私聊对象不在线, 私聊对象在离线托管.
- **FLAG_FORBID** drops lines silently (`srv/session.rs:11515`).
- **Client rules:**
  - Client 2 s interval with the guild-channel exemption, and the 60 s repeat check on 公/区/近 (`GC/Status.cpp:591-628`, `core/reduce.rs:1505-1547`).
  - NameBox 18 bytes and ChatBox 78 bytes.
  - Tab, Enter, Up/Down history, and Alt+1..7.
  - Hover hints: 世界频道[ALT+1] … 私聊频道[ALT+6], 频道开关, 字体颜色, 回车.
  - Clear confirmation text "确定要清空聊天记录和系统信息吗？".
- **Chat window:**
  - Default chat window 390–479 = 7 lines, system log 491–522 = 3 lines (`B2/KmOption.cpp:62-65`, `cli/.../log.rs:8-13`).
  - Line formats 【公】X：Y, 【私】你对X说：Y, 【系】…, 【GM】….
  - GM banner colour (233,113,33).
  - Ctrl+left-click a sender: NameBox + focus, no channel switch.
  - Ctrl+right-click a sender: ChatMenu.
- **Overhead bubble:** 10 s, Y offsets (−32, −12 with a guild, −20 when vending), dimmed background.
- **History dropdowns:** ChatBoxLog/NameBoxLog geometry (182,438,325x140) and (115,438,65x140).
- **Ranking:**
  - Six categories and their titles.
  - Column headers, including the source typo 姓别 and the guild headers 等级/人数/帮主.
  - Request-once-per-session cache; clicking a row writes column 0 to NameBox (also for guilds).
  - 杀手榜 uses 荣誉.
- **留言 window:**
  - Window rect 490,18,309x376.
  - Three colour tiers: seller (255,255,128), self white, others (100,230,255).
  - 20-message cap, owner-only DEL, click row → NameBox.
- **UserData window:**
  - Labels 昵称/好感/等级/声望/情侣|配偶/职业/帮派/关系/位置.
  - 配偶/情侣 relation for the partner.

---

## Findings

### CHAT-01 — S2 — An expired 公聊令牌 still waives the world-chat fee
- **Original:** the token is looked up with `FindCarryItem(Spc,"公聊令牌",1)`, which skips items where `IsOutOfDate()` is true (`GS:3425`, `GS:19621-19633`). The item description is "有效期内可以免除公聊费用" (`xlqy3/data/items/catalogue.json`, item `item/ea1f45f3fe8c267f`). It is sold for 3000 元宝 (`data/items/shops.json:8734-8738`).
- **Remake:** `carries_token` only tests name and quantity, and ignores `expires_at_day` (`srv/world_chat.rs:81-88`). Other token checks do test expiry, e.g. the vending license (`srv/vending.rs:105`).
- **Fix:** in `srv/world_chat.rs` `carries_token`, add `&& !crate::inventory::is_expired(item, crate::inventory::source_local_day())`, or pass `today` into `admit`. Add a test for an expired token.

**状态：已修复（c080da004）**

### CHAT-02 — S3 — Text emotes (`/hi` …, emote.ini) and the Alt+right-click 表情 menu are missing
- **Original:**
  - **Text expansion:** a line starting with `/` is looked up in `emote.ini`, which has 437 sections (`?`, `:)`, `admire2`, `hi`, `kill`, `marry`, s1–s52, v1–v161, f1–f11 …). Each section has three variants: `myself`, `target` (uses `$S`/`$M`) and `others`. NameBox is the target (`GC/ChatLog.cpp:70,307-324,343-371`). The client sends `To = NameBox` on every channel (`GC/Status.cpp:672`).
  - **Emote menu:** Alt+right-click on a player opens a 7-item menu: 问候/敬佩/爱慕/求婚/安慰/威胁/再见 (`GC/GameMain.cpp:770-775`, `GC/EmoteMenu.cpp:28-34`). It sends `/hi`, `/admire2`, `/like`, `/marry`, `/baobao`, `/kill`, `/bye` on the current channel. The cooldown is 10 s on the world channel and 1 s on other channels (`GC/EmoteMenu.cpp:51-93`).
  - **Overhead:** emote output also shows over the speaker's head.
- **Remake:**
  - There is no emote.ini data and no expansion (grep finds no `admire2` or `emote.ini`).
  - Alt+right-click on a player just casts the quick skill (`cli/game_render/input/pointer/mod.rs:163-185`).
  - The `to` field is cleared for non-private channels (`core/reduce.rs:1306-1310`).
- **Note:** the 2026-11-15 user decision removed the *face palette and `#XX` images*. It did not mention text emotes or the EmoteMenu. Confirm with the user whether they also fall under that decision.
- **Fix, if kept:**
  - Convert `仙侣奇缘2/emote.ini` (GBK) to a declaration file under `data/social/`.
  - Expand `/cmd` in `core/chat_route.rs` (`chat_window_label`), with `$S`/`$M` substitution, the three variants and a fallback to raw text.
  - Send `to` = chat target on all channels.
  - Add an Alt+right-click branch in `right_click::popmenu`, with a new `EmoteMenu` model next to `core/chat_player_menu/`.

**状态：不修（用户决定不做表情）**


### CHAT-03 — S3 — Unknown `/…` lines are shown; the source hid them
- **Original:** "防止发错系统命令被玩家看到". If a `/` line does not expand to an emote, it is not added to the chat log or shown overhead, for the sender or the receivers (`GC/ChatLog.cpp:309-313`).
- **Remake:** any line is displayed verbatim (`core/chat_route.rs:57-68`, `client/crates/wire/src/decode.rs:5661-5671`). Only `/运营`, `/gm` and `/通天塔`/`/tower` are intercepted, on the server (`srv/session.rs:18278-18283`).
- **Fix:** in `decode.rs` `S2cKind::Chat`, or in `chat_window_label` and the bubble observer, drop chat-window lines whose text starts with `/` and has no emote match. Do this together with CHAT-02.
- **状态：已修复（f99c407b0）**

### CHAT-04 — S3 — The client chat commands `/解散帮派` and `/删除好友` are missing
- **Original:** `ParseCommand` runs before sending:
  - `/解散帮派` → `GpMenpai->Dismiss()`.
  - `/删除好友` → deletes the NameBox name as a friend.
  - `/占用内存` → debug.
  - A handled command is added to history and not sent (`GC/Status.cpp:600-609,719-740`).
- **Remake:** there is no client parsing; the line is sent as ordinary chat, which costs 100 gold on the world channel (no grep hits for either command).
- **Fix:** in `core/reduce.rs` `UiEvent::ChatSubmit`, intercept the two strings and emit the existing guild-dismiss and friend-delete `ServerAction`s. `/占用内存` can stay n/a.
- **状态：已修复（f99c407b0）**

### CHAT-05 — S3 — Client-side refusal texts differ from the source
- **Original:** the client refuses before sending (`GC/Status.cpp:611-664`):
  - "20级以下不能使用世界频道发言"
  - "10级以下不能使用区域频道发言"
  - "您还没有组队"
  - "您还没有帮派"
  - "没有私聊对象"
- **Remake:**
  - There is no client gate for level, team or guild. The player sees the **server** wording "20级以下不能使用公聊频道" / "10级以下不能使用区域频道" (`srv/world_chat.rs:32,38`).
  - An empty private target shows the non-source text "请输入私聊对象" (`core/reduce.rs:1313`).
  - The web companion shows "私聊请填写对方名字" (`client/crates/web-facade/src/client/game_events.rs:48-50`).
- **Fix:** add the source client checks to `chat_send_refusal` (`core/reduce.rs:1505`), with level from `world.char` and team/guild membership from the snapshot, in source order: repeat → level. Replace both private-target strings with "没有私聊对象".

**状态：已修复（7d1cd2160）**

### CHAT-06 — S2 — The server has no chat length cap; the web companion bypasses the client limits
- **Original:**
  - The wire struct caps text at `Text[80]` (`B2/KmMsgDef.h:421-426`).
  - The server truncates to 79 bytes before its checks (`GS:3402,3459`) and its notices (`GS:6578`).
  - The client limits input to 78 bytes.
- **Remake:**
  - The decoder accepts any length (`server/crates/shared/src/encode.rs:4014-4021`). `admit` and `deliver_source_chat` forward it unchanged.
  - The web composer allows `maxLength={100}` characters, about 200 GBK bytes (`web/ui/chat/ChatPanel.tsx:83`).
  - The facade does not truncate (`game_events.rs:43-57`).
- **Fix:**
  - In `srv/session.rs` `C2sMsg::Chat`, truncate (or reject) text to 79 GBK bytes before `admit`, reusing `encoding_rs` as in `world_chat::gbk_len`. Also truncate `to` to 18 bytes.
  - Use the same GBK truncation in `web-facade` `send_chat`, and set the composer limit by bytes.

**状态：已修复（c080da004）**

### CHAT-07 — S3 — The web companion lacks the 2 s interval and the 60 s repeat check
- **Original:** both are client-side rules (`GC/Status.cpp:594-599,612-640`).
- **Remake:** they live only in the Bevy `core/reduce.rs`. The web path `game_events.rs:43-57` sends immediately. The server-side 1-minute rule covers 公/区 only, not 近.
- **Fix:** route the web send through the same `chat_send_refusal` logic, either by extracting it into `xlqy_core` as a pure function or by calling the reducer.

**状态：不修（网页伴侣功能缺口）**


### CHAT-08 — S3 — Local notices are not kept in the system log
- **Original:** every client notice is a real 【系】 line in the 1000-line, scrollable system log via `GpSystemLog->AddLog`. This includes 你打开了X聊, 你关闭了X聊, 发言间隔时间太短 and 请不要在短时间内说相同的话 (`GC/Status.cpp:569,583,589,597,616`).
- **Remake:**
  - They are a single transient `model.chat_notice`, painted as the last system-log row (`cli/.../log.rs:231-247`).
  - The notice is overwritten by the next one and cleared on send or on a target change (`core/reduce.rs:1236-1238,1311`).
  - It cannot be scrolled back.
- **Fix:** append local notices as `ChatLine{channel: SYSTEM}` to `world.chat_log`. The pattern already exists in `core/action_feedback/update.rs:24-30`. Retire `chat_notice` for these.

**状态：已修复（7d1cd2160）**

### CHAT-09 — S3 — Overhead bubbles only for the 近 channel
- **Original:** every non-private channel line (世界/区域/近/队/帮) is shown over the head of the speaker when the speaker is on screen, including your own lines (`GC/ChatLog.cpp:327-340`).
- **Remake:** the bubble only appears for `NEAR` (`cli/game_render/actors/chat_bubble.rs:36-40`). Its comment claims this is source behaviour, which is incorrect.
- **Fix:** in `OverheadChatState::observe`, accept `WORLD..=GUILD` (exclude `PRIVATE`), and respect the channel switch (see CHAT-17).

**状态：已修复（4099913b4）**

### CHAT-10 — S3 — The system-log option filters are over-broad and hide unrelated messages
- **Original:** the three options gate exactly one client message each:
  - 好友上下线提示 → only "好友『%s』上线了/下线了" (`GC/GameMain.cpp:1435-1447`).
  - 物品提示开关 → only "你得到了%s，数量：%d" on pickup (`GC/GameMain.cpp:2347-2351`).
  - 金钱提示开关 (`m_GoldTip`) → read and saved but **never used**, so it is a no-op (`B2/KmOption.cpp:56,111`; no other reference).
- **Remake:** the filters are substring heuristics over all system lines (`cli/.../log.rs:159-186`):
  - Any line with "得到" is hidden, which includes "你得到了{exp}经验" and "你得到了{numen}元神" (server line `tr!(fmt "你得到了{exp}经验")`).
  - Any line with "银两" or "gold" is hidden, which hides refusals such as gold-shortage messages.
  - Any line with "上线" or "下线" is hidden.
- **Fix:**
  - Tag the two source notices with a typed kind, either at the server or in the wire projection, and filter on the tag.
  - Make 金钱提示 a no-op (source behaviour) or keep it explicitly documented.
  - Remove the substring matching.

**状态：已修复（7d1cd2160）**：两个开关只按整句模板过滤（好友『…』上线了/下线了；获得物品: / 拾取了 ），金钱提示保持无效，与原版一致

### CHAT-11 — S4 — The chat and system logs share one 1000-line buffer
- **Original:** each list has its own 1000-line cap (`GC/ChatLog.cpp:301-305`, `GC/SystemLog.cpp:208-212`).
- **Remake:** one `chat_log` is capped at 1000 (`decode.rs:5666-5670`), so system spam evicts chat history.
- **Fix:** cap per route in `decode.rs`, or keep two vectors.
- **状态：已修复（90041dceb）**

### CHAT-12 — S3 — 留言 length counted in characters, not GBK bytes
- **Original:** the client `m_WordBox.m_MaxLength = 28` bytes, i.e. 14 CJK characters (`GC/LeaveWordLog.cpp:61`). The server truncates to 39 bytes (`GS:3888-3889`).
- **Remake:** the client limits 28 *chars* (`cli/screen_ui/vending/messages.rs:183,196`). The server rejects more than 28 *chars* with `vending-word-too-long` (`srv/vending.rs:27,55-57`), so up to 56 bytes are accepted.
- **Fix:** use `xlqy_core::truncate_source_bytes(…, 28)` in `messages.rs`. In `srv/vending.rs` `post_word`, compare the GBK byte length with 28 (or truncate to 39 as the source does).

**状态：已修复（7d1cd2160）**

### CHAT-13 — S3 — The chat and system windows cannot be resized or moved
- **Original:**
  - The 长度 (top) handle drags the height; the 移动 (bottom) handle drags the window.
  - Positions persist per user as 聊天栏上/下 and 系统聊天栏上/下 (`GC/ChatLog.cpp:49-68,187-242`, `GC/SystemLog.cpp:44-63,127-177`, `B2/KmOption.cpp:62-65`).
  - Clicking the strip above or below the thumb pages through the log.
- **Remake:** the windows are fixed (`CHAT_TOP/BOTTOM`, `SYSTEM_TOP/BOTTOM` consts, `cli/.../log.rs:8-13`). The up and down buttons are page buttons, not drag handles (`log.rs:299-330`).
- **Fix:**
  - Store the up/down positions in `UiModel` and persist them in `cli/runtime/options_pref.rs`.
  - Make the `up`/`down` controls in `draw_scrollbar` draggable with the source clamps: chat ≥ 30, chat ≤ 530 or ≤ the system top − 12, system ≥ 60 and ≤ 522.
  - Reset to 448/479 and 491/522 when 系统消息栏开关 is toggled on (`GC/Option.cpp:136-145`).

**状态：不修（功能缺口（窗口缩放/移动））**


### CHAT-14 — S3 — Channel-menu labels differ
- **Original:** 世界频道 / 区域频道 / 附近频道 / 队伍频道 / 帮派频道 / 私聊频道 (`GC/Channel.cpp:30-35`).
- **Remake:** `ChatChannel::name()` gives 世界 / **本图** / 附近 / **组队** / 帮派 / 私聊 (`core/event.rs:282-290`). It is used by `menus/channel.rs:64`. "本图" does not appear anywhere in the source.
- **Fix:** add a `source_menu_label()` that returns the six source strings, and use it in `menus/channel.rs`.

**状态：已修复（4099913b4）**

### CHAT-15 — S4 — Chat colours are not saved; default colours and the system colour are approximated
- **Original:**
  - Per-user saved colours, read as RGB565 defaults (`B2/KmOption.cpp:66-72,121-127`): 公 white, 区 (230,48,230), 近 (49,226,230), 队 (49,226,49), 派 (230,255,0), 私 (49,149,255), 系 (230,48,49).
  - The system colour can be changed after Alt+7 (`GC/ColorMenu.cpp:211-235`).
- **Remake:**
  - Defaults are palette indices `[19,13,7,6,5,8]`, i.e. (255,0,255), (0,255,255), etc. (`core/model.rs:618`).
  - The system log uses palette index 4 = (255,0,0) (`cli/.../log.rs:228`).
  - Colours are not persisted; `options_pref.rs` stores only the 25 checkboxes.
  - The system colour cannot be chosen, because `ChatSystemChannel` does not change the colour target (`core/reduce.rs:1211-1217`).
- **Fix:**
  - Store the 7 RGB values instead of indices, with the source defaults.
  - Persist them in `options_pref.rs` (keys 公/区/队/友/私/派/系, as in the source).
  - Let Alt+7 make the system colour the colour-menu target.

**状态：不修（功能缺口（颜色保存））**


### CHAT-16 — S4 — Colour-menu geometry
- **Original:** the 4x7 grid uses 15x20 cells at `(i*15+6, j*20)` in a 70x140 menu, and each cell draws the glyph "■" (`GC/ColorMenu.cpp:147,180-190`).
- **Remake:** 15x15 cells (`menus/color.rs:24-29`).
- **Fix:** set the row pitch to 20.

**状态：不修（仅布局几何差异）**


### CHAT-17 — S4 — Muted channels are kept and shown again when unmuted
- **Original:** a line on a switched-off channel is dropped on receipt. It is never stored and never shown overhead (`GC/ChatLog.cpp:294-296`).
- **Remake:** all lines are stored and filtered only at paint time (`cli/.../log.rs:22-25`), so unmuting reveals old lines. Bubbles ignore the switch.
- **Fix:** optional. Drop lines in `decode.rs` `S2cKind::Chat` when `chat_channel_enabled[channel]` is false (needs the model), or accept this as an improvement.
- **状态：不修（审计列为可选；按接收丢弃需把频道开关下放到解码层。保留消息、开关只在绘制时过滤，按有意改进保留）**

### CHAT-18 — S4 — Long chat lines wrap; the source truncates
- **Original:** one row per line, drawn with `DrawEmote` and clipped at the screen edge (`GC/ChatLog.cpp:97-118`).
- **Remake:** wraps at 480 px into several rows (`cli/.../log.rs:26-37,384-401`).
- **Fix:** optional. Drop the wrapping to match the source.
- **状态：不修（审计列为可选；长行折行可完整显示内容，原版截断是显示限制，按有意改进保留）**

### CHAT-19 — S4 — The channel-menu switch logs a notice; the source switch was silent
- **Original:** clicking a `m_Switch[i]` in the Channel menu only toggles the switch and recolours the button (`GC/Channel.cpp:49-60`). Only `SetChannel` (the bar buttons, right-click, Alt+N) logs 你打开了/关闭了X聊.
- **Remake:** the menu filter uses `ChatChannelFilter`, which always logs (`menus/channel.rs:55-58`, `core/reduce.rs:1222-1231`).
- **Fix:** add a silent toggle event for the menu.
- **状态：已修复（90041dceb）**

### CHAT-20 — S4 — Clearing the chat also clears the GM banner
- **Original:** 删 → `OnClearChatClick` clears only the two lists. `m_GmLog` stays (`GC/Status.cpp:22-26`).
- **Remake:** `chat_log.clear()` removes the banner line too (`core/reduce.rs:57`, `log.rs:134-141`).
- **Fix:** keep the newest GM line in its own field.
- **状态：已修复（90041dceb）**

### CHAT-21 — S4 — The 删 button shows a hover hint the source did not have
- **Original:** `m_Button[16].SetText("删")`, with no `SetHint` (`GC/Status.cpp:285` region, the SetText list).
- **Remake:** tooltip "删" (`controls.rs:179`).
- **Fix:** return "" for `clear`.
- **状态：已修复（90041dceb）**

### CHAT-22 — S4 — ChatMenu 组队 differs
- **Original:** four items 私聊/好友/屏蔽/组队. 组队 → `GpSeeTeam->SendSeeTeam` → `SendCommand("组队", Name)` (`GC/ChatMenu.cpp:28-31,67-69`, `GC/SeeTeam.cpp:194-198`). 好友 refuses yourself and existing friends on the client (`GC/Friend.cpp:221-228`).
- **Remake:** five items. 组队 = `teaminvite` and an extra 申请 = `teamapply` (`core/chat_player_menu/model.rs:4-41`).
- **Fix:** keep four items. Map 组队 to the server verb that matches `组队` (see the social audit for SeeTeam).

**状态：不修（仅菜单差异，功能缺口）**


### CHAT-23 — S4 — The 留言 delete hint differs
- **Original:** the 留言 button has the hover hint "按DEL键删除选中留言" for everyone (`GC/LeaveWordLog.cpp:57`).
- **Remake:** the painted text "按 Delete 删除选中留言" is shown only to the owner (`messages.rs:100-108`). There are 20 visible rows; the source list is 294 px / 14 = 21 rows.
- **Fix:** move the text to the post button's tooltip and use the source string.
- **状态：已修复（90041dceb）**

### CHAT-24 — S4 (original bug n/a) — Local echo of refused lines
- **Original:** the client paints its own line *before* the server refuses it, e.g. for a lack of gold or the repeat rule (`GC/Status.cpp:674`).
- **Remake:** the server echoes the line only on success (`srv/session.rs:11575`). This is effectively fixing an original UI bug: n/a. It is recorded so nobody "restores" it.

**状态：不修（原版缺陷，不照搬）**


### CHAT-25 — S4 — History dropdown interaction
- **Original:** the hovered row is highlighted (`m_ItemIndex` follows the mouse), and the list has its own scrollbar. Clicking a row sets the text without forcing focus (`GC/ChatBoxLog.cpp:56-88`).
- **Remake:** the wheel scrolls and there is no scrollbar. Selecting a row also focuses the editor (`history.rs:46-90`, `core/reduce.rs:1263-1281`).
- **Fix:** cosmetic only.
- **状态：不修（审计注明仅外观差异；悬停高亮已有，滚动条与选中后焦点属外观细节）**

### CHAT-26 — S4 — UserData 关系 default
- **Original:** `GetString(Name,"关系","无")`. The key is never written anywhere, so every non-partner friend shows **无** (`GC/UserDataLog.cpp:181-194`).
- **Remake:** 好友 (`srv/session.rs:20517-20524`).
- **Fix:** use "无".
- **状态：已修复（7b714bc6e）**

### CHAT-27 — S4 — Inspecting an offline friend
- **Original:** the client does not query the server. It shows the favour pop-up instead (`m_ShowFavor`, `GC/Friend.cpp:398-412`).
- **Remake:** the server answers "该好友当前不在线" (`srv/session.rs:20555-20564`).
- **Fix:** handle this in the friend UI (coordinate with the social audit).
- **状态：不修（客户端已对齐：离线好友行点击只本地选中并显示好感，social/view.rs 仅对在线好友发 FriendInspect；服务端提示只是竞态兜底）**

### CHAT-28 — S3 — 全区第N名 is never filled in; it always shows 没有排名
- **Original:**
  - `QueryTop1000` loads `top1000` hourly (`GS:7811-7821`).
  - `m_Rank` is set at login (`GS:17154`) and sent to the client (`GS:6311`).
  - The State and SeeState windows show "全区第%d名" or "没有排名" (`GC/State.cpp:229-233`, `GC/SeeState.cpp:132-136`).
- **Remake:** `player.rank` is only ever reset to 0 (`srv/db.rs:1498`) and projected (`srv/snapshot.rs:409`, `srv/session/projection.rs:272`). Nothing computes it.
- **Fix:** compute the rank from the same input as `ranking::player_rows`. The `top1000` ordering is unknown (see "Could not verify"); the level ranking is a reasonable default. Set it at login and on the hourly refresh, in `srv/ranking.rs` and the login path in `srv/session.rs`.

**状态：已修复（2ecb3155c）**

### CHAT-29 — S4 — Rankings are live; the source used an hourly snapshot
- **Original:** `QueryTopTen` runs at start-up, every 3600 s, and on the GM command `/topten` (`GS:143,8250-8253,16672`).
- **Remake:** each request scans every stored player (`srv/session.rs:12938-12943`, `db::active_players`).
- **Fix:** optional. Cache the rows hourly in `World`. This also bounds the database cost.

**状态：不修（全区排名已改为每小时刷新快照）**


### CHAT-30 — S3 — No GM announcement path, so the 【GM】 banner and GM private messages never appear
- **Original:** the operator commands `/message` → `SendGmMessage` (`CH_GM`, 【GM】 top banner to all), `/say name text` → private from "GM", and `/messagebox` → 系统消息 popup (`GS:17000-17019,17638-17664`). ForbidPlayer `/forbid` sends "发言怀疑含有敏感词语被禁言%d分钟" (`GS:7533-7548`).
- **Remake:**
  - The client renders the banner route (`core/chat_route.rs:39`, `log.rs:128-157`), but no server code emits `chat_channel::GM` (grep is empty).
  - `/运营` has no announce, say or forbid subcommand (`srv/session/operations.rs:136-185`).
  - `FORBID_CHAT` can never be set (`srv/source_flags.rs:22`; no setter).
- **Fix:** add `/运营 公告 <text>` (broadcast `S2cMsg::Chat{channel: GM}` truncated to 79 bytes), `/运营 私聊 <name> <text>` (from "GM") and `/运营 禁言 <name> [minutes]` (set the flag and send the source text) in `srv/session/operations.rs`.

---

**状态：不修（功能缺口（GM 公告通道））**

## Could not verify
- **`top10_0..5` and `top1000` ordering, filters and tie-breaks.** They are MySQL tables or views populated outside the source tree (`GS:7753-7821` only does `select *`). Unknown: whether 财富 = gold + bank (the remake's guess, `srv/ranking.rs:17-19`), whether GM or banned characters are excluded, and the guild sort key.
- **The 公聊令牌 expiry mechanism.** The item says "有效期内…" and has the script `\task\物品\公聊令牌.txt`. The script file was not found in the local trees, so it is unconfirmed whether using it sets `m_Date` or whether it is bought pre-dated. CHAT-01 holds either way, because `FindCarryItem` checks expiry.
- **Whether `m_Check[10]` (free world lines) persisted across logins in the source.** I did not trace its save. The remake keeps it only in runtime `PlayerState` default 0 (`server/crates/shared/src/models.rs:3247,3446`).
- **Whether the user's 2026-11-15 "删掉聊天表情包" decision is meant to include text emotes and the EmoteMenu (CHAT-02/03).** This needs a user confirmation.
- **Rendering details.** I did not check the exact pixel layout of the TopTen and ranking windows, the bubble text colour 0xfff0, or the 摆摊留言.Img art (the doc already notes it is missing). No visual run was made; this audit is code-only.
- **The assistant auto-chat** (`Assistant.cpp:1265-1280` `SendChat`) belongs to the assistant area and was not audited here.
- **PopMenu (Ctrl+right-click on a player) and PartnerMenu (Shift+right-click).** Both are social/marriage areas. Note that Shift+right-click on a player also has no handler in `pointer/mod.rs`.
