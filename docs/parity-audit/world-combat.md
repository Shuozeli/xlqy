# Parity audit: map, movement, combat and monsters (WORLD)

Read-only audit, 2026-11-22. I read the working tree as it was.

- **Original:** `~/projects/xlqy/xlqy2`, abbreviated as:
  - `C/` = `GameClient/Src`
  - `S/` = `GameServer/Src`
  - `B/` = `blade2/src`
- **Remake:** `xlqy-game/`, abbreviated as:
  - `cl/` = `client/`
  - `sv/` = `server/crates/server/src`
  - `sh/` = `server/crates/shared/src`

**The earlier review.** `docs/cpp-parity-code-review-2026-11-14.md` was removed from the tree in fadcbb2a5. I read it from git (`git show fadcbb2a5^:xlqy-game/docs/cpp-parity-code-review-2026-11-14.md`). Its 68 items (M1–M12, H1–H4, C1–C11 and others) are marked fixed, and I did not re-report them. Where I re-checked one of those areas, the coverage table says "matches".

## 1. Coverage table

| # | Behaviour (original) | Original source | Remake source | Result |
|---|---|---|---|---|
| 1 | Hotkeys A/E/R/S/T/N/Y/W/B/D/O/F/L/P open windows | C/GameMain.cpp:413-473 | cl/src/game_render/input/hotkeys.rs:150-166 | Matches (`J` is a remake addition) |
| 2 | K = assistant, Ctrl+K = start or stop it | C/GameMain.cpp:407-412 | hotkeys.rs:70-76 | Matches |
| 3 | Z sit, X always-run (blocked while combining), Q mount, H help, M world map, C minimap NPC dots, G 藏珍阁 | C/GameMain.cpp:452-480 | hotkeys.rs:78-105 | Matches |
| 4 | `-`, `+` and `` ` `` resize the minimap, Tab toggles it, Space auto-picks, Esc opens the exit menu | C/GameMain.cpp:481-496 | hotkeys.rs:99-104; input/mod.rs | Matches; Space choice differs, see WORLD-13 |
| 5 | F1–F10 quick skills, keys 1–7 quick items (only 5 slots exist), Alt+1..7 chat channel | C/GameMain.cpp:497-535; Status.cpp:201,512-524 | hotkeys.rs:40-63 | Matches |
| 6 | PageUp/PageDown turn the character and send `SendSpcDir` | C/GameMain.cpp:536-545; B/KmObj.cpp:462; B/KmNpc.cpp:1489 | Not bound; a test asserts it is unbound | **WORLD-08** |
| 7 | Left click: snap to cell centre, ground run, close windows if that option is on | C/GameMain.cpp:661-758 | pointer/mod.rs:200-248 | Matches (H1 fix) |
| 8 | Left click on an object: select it and act (talk, attack, peel, dig, gather, chest) | C/GameMain.cpp:667-707, 2191-2277 | pointer/mod.rs:150-205 | **WORLD-02** (hit test and priority) |
| 9 | Shift+left click: send pet or summon to attack, or to run to a point | C/GameMain.cpp:690-735 | input/companions/dispatch.rs | Matches |
| 10 | Ctrl+left click on the ground: forced attack swing (`NPC_ATTACK`, action 13/14) | C/GameMain.cpp:736-744; B/KmNpc.cpp:319-370 | No branch | **WORLD-03** |
| 11 | Alt+left click: jump | C/GameMain.cpp:745-751 | pointer/mod.rs:222-229 | Matches |
| 12 | Clicks ignored while vending, dead, or a script is running | C/GameMain.cpp:636-647, 728-733 | pointer/mod.rs:96-118 (script and modal only) | **WORLD-12** |
| 13 | Right click: repeat the current quick skill; Ctrl = player menu, Alt = emote menu, Shift = partner (情侣) menu | C/GameMain.cpp:759-788 | right_click/mod.rs, right_click/player_menu.rs | Ctrl matches; Alt removed on purpose (user decision); Shift missing, **WORLD-09** |
| 14 | Holding the button repeats the run every 480 ms; held more than 3 repeats sets always-run | C/GameMain.cpp:2456-2482 | pointer/held.rs | Matches, with one addition: the run also continues from its last path point (the source stands there, so a mount that reaches a near pointer between two repeats ran and stood in turns) |
| 15 | Cursor shapes (move, pick, talk, attack, repair, identify) | C/GameMain.cpp:2191-2277 | cl/src/screen_ui/cursor/mod.rs | Matches |
| 16 | Minimap: three sizes, panorama, right-drag to pan, left click to auto-move, any click cancels auto-move | C/SmallMap.cpp:46-77,244-298,697-744; C/GameMain.cpp:590-613 | hud/minimap/mod.rs; hud/minimap/search.rs | Matches |
| 17 | Minimap compass corners (isometric) | C/SmallMap.cpp:79-85 | hud/minimap/mod.rs:226-241 | **WORLD-07** |
| 18 | Minimap cursor coordinate `[x/128,y/64]` beside the cursor | C/SmallMap.cpp:347-389 | hud/minimap/mod.rs:243-262 | **WORLD-06** |
| 19 | Minimap dots: NPC green, blue or red by action; players yellow (hidden when stealthed); team purple; self white | C/SmallMap.cpp:127-200 | hud/minimap/mod.rs:23-51,165-185 | Matches, except self colour (**WORLD-15**) |
| 20 | Minimap names of task and VIP NPCs, taken from the map NPC file | C/SmallMap.cpp:304-343; C/TaskLog.cpp:395-460 | hud/minimap/mod.rs:209-222 | **WORLD-10** |
| 21 | Search an NPC name or `x,y` (×128/×64); "not found" message box | C/SmallMap.cpp:605-658 | cl/crates/core/src/reduce.rs:1420-1450 | Matches; message box vs line, **WORLD-17** |
| 22 | World map (M): 世界地图.jpg, position from WorldMap.ini, any click or key closes it | C/WorldMap.cpp | hud/popups.rs:53-123 | Matches; fallback position differs (WORLD-16) |
| 23 | Camera smoothing (MoveMap) and clamp | C/GameMain.cpp:186-220 | movement_sync/camera.rs | Matches (M9) |
| 24 | Path search (KmMapPath) and occupancy | B/KmMapPath.cpp | sv/passability.rs; movement_sync/local_route.rs | Path search matches; scratch limit raised, **WORLD-18**. Occupancy is dropped on purpose since 3.0: only walls and terrain block |
| 25 | Melee and magic damage formula: hit/dodge, percent skills, 怒气 +10 %, crit 5 % + bonus doubles, level scaling, defence curve, shield, elemental add-ons, 五行 conquer and generate, min = level, max = LifeMax | S/GameMain.cpp:7330-7482, 12432-12453 | sh/formulas.rs:548-676 | Matches |
| 26 | Attack range: melee 128×64; magic 400×300 plus aim check 260×160; talk NPCs immune | S/GameMain.cpp:4311-4504 | sv/combat.rs; sv/world.rs | Matches (C7 fix) |
| 27 | Double-damage flag; weapon and armour wear; 怒气 gained on hit; hit clears 眩晕 | S/GameMain.cpp:4506-4572, 4891-4956 | sv/combat.rs:1265-1310 | Matches (C5 fix) |
| 28 | Monster "standing" check (怪物站立检测 = 1): hits on a standing, untargeted-to-others monster are ignored | S/GameMain.cpp:236,4524-4532 | Not present | Not applicable (see §3) |
| 29 | Kill exp: level + 20, team activity multiplier, boss class × 100, gap ≥ 20 gives 1, team modes exclusive (+5 %/member, 5 % to others) and shared (+10 %/member ÷ N), numen +1, partner and apprentice bonus, top-damage owner gets the drops and script | S/GameMain.cpp:14175-14330 | sv/combat.rs:1950-2180; sv/party.rs | Matches |
| 30 | Drops: random count, 1/Ratio per key, quality, ±64/±32 scatter, owner by team item mode, rotation | S/GameMain.cpp:5524-5620 | sv/loot.rs; sv/party.rs:211-232 | Matches |
| 31 | Pickup: range 200 (isometric), owner check "不能拾取别人的物品", protection 30 s, vanish 90 s | S/GameMain.cpp:212-213,3036-3081,3149-3177 | sv/world.rs:1068-1078 | Matches |
| 32 | Monster aggro: client 200 (isometric distance) every 1 s, plus a server scan of 300×200 every 10 s; dropped at 400×200 | B/KmNpc.cpp:958-1034; S/GameMain.cpp:18730-18754, 6593-6660 | sv/world.rs:1335-1400,1514-1535; world/combat_rules.rs | Matches |
| 33 | Idle monster heals 1/3 every 10 s and clears damage credit when full; respawn after the relive time, at a fixed or random position | S/GameMain.cpp:6593-6660, 16173-16189 | sv/world.rs:1240-1325 | Matches |
| 34 | Idle monster wander (NpcRandomRun: 1/10 chance every 4 s, ±300/±200) | C/GameMain.cpp:3776-3805; S/GameMain.cpp:4259-4285 | Not present ("NPCs do not patrol") | **WORLD-05** |
| 35 | Death by a monster: 免死金牌, 20 % wear, death script | S/GameMain.cpp:4891-4956 | sv/death.rs:120-133 | Matches |
| 36 | Death by a player: PK value, arena (比武) exp, notices, 仇人, punishment table, prison | S/GameMain.cpp:4957-5100, 6212-6290 | sv/death.rs:150-296; sv/session.rs | Matches |
| 37 | Revive menu (回城, 还魂丹, paid weak or full: 100 or 150 × level × (class + 1)); arena limit of 3 | 主角复活.txt; S/GameMain.cpp:20530-20586 | sv/death.rs:298-400; sv/task_ir.rs:3640-3680 | **WORLD-04**, WORLD-14 |
| 38 | Floating hurt numbers 数字1–4 and the 经验 label; rise and fade | C/GameMain.cpp:1250-1280,1503-1540,2608-2616; B/KmEffect.cpp:125-188 | cl/src/game_render/hurt_numbers/* | Matches |
| 39 | System-log lines for every gold, exp, numen, fame and favor change, gains and losses | C/GameMain.cpp:2568-2688 | Only kill gains (sv/session/gain_messages.rs) | **WORLD-01** |
| 40 | Item-received line "你得到了%s，数量：%d" (物品提示 option) | C/GameMain.cpp:2347-2352 | Missing; option filter guesses by text | **WORLD-11** |
| 41 | Names: 可剥取, 五行, 切磋/仇杀, pet owner, colour by class or honour; HP bar colour by thirds | B/KmObj.cpp:168-290 | game_render/actors/name_label.rs; actors/mod.rs:103 | Matches |
| 42 | Knock-off-mount chance when hit (1/5) | C/GameMain.cpp:1259-1264 | sv/session.rs (`knock_off_mount_after_hit`) | Matches |
| 43 | PK rules (IsCanPk) | S/GameMain.cpp:17886-17950 | sv/combat.rs:94-121; sv/social.rs:181 | Matches (recent work) |

## 2. Findings

### WORLD-01: Gold, exp, numen, fame and favor changes are not logged as the original does (S2)

- **Original.** The client logs every stat change it receives:
  - **Gold** (C/GameMain.cpp:2568-2586): "你得到了N仙币" for gains of 10 or more (with the 拿起.wav sound) and "你失去了N仙币" for losses of 10 or more.
  - **Exp** (C/GameMain.cpp:2608-2630): "你得到了N经验" for gains of 1000 or more, and "你失去了N经验" for losses of 10 or more.
  - **Numen** (C/GameMain.cpp:2632-2649): gains and losses of 10 or more.
  - **Fame** (C/GameMain.cpp:2651-2668): every gain or loss.
  - **Favor** (C/GameMain.cpp:2670-2688): gains and losses of 10 or more.

  These lines cover every source of change: shop purchases and sales, repairs, revive fees, death penalties, quests and items. This is exactly the "商店不展示花费的金钱" example the user gave.
- **Remake.** Only the kill reward emits lines, and only gains of exp, numen and favor (sv/session/gain_messages.rs:9-28, called once at sv/session.rs:9257). There are no "你失去了…" lines anywhere: the PvP death penalty in sv/death.rs:274-296 is silent. There are no 仙币 or 声望 lines at all.
- **Fix.** Derive the lines in the client from deltas in `WorldSnapshot.char` (gold, exp, numen, fame, favor), using the original thresholds. This copies `RecvSpcGold` and its siblings exactly, and covers every server path at once. A good place is the inbox world-store update (cl/src/runtime/inbox/world_store.rs), pushing lines onto the system channel. Then remove the server-side `source_gain_lines` so lines are not doubled. Play 拿起.wav on gold gains of 10 or more.

**状态：已修复（c080da004）**

### WORLD-02: Click picking disagrees with the hover and cursor, and ignores the original priority (S2)

- **Original.** A click uses `m_SelObj`, the same object `SelectObject` picked for the cursor and highlight (C/GameMain.cpp:2191-2277, 667-707).
  - The hit test is the sprite (`KmObj::PtInObj`, B/KmObj.cpp:395-439).
  - The priority order is: stall sign, then ground items, then NPCs, then players, pets and summons.
- **Remake.** The cursor and highlight use a 64×108 box above the feet (cl/src/screen_ui/cursor/selection.rs:18-38). The click uses its own picker instead: the nearest entity whose feet point is within 36 px of the click (cl/src/game_render/input/pointer/mod.rs:150-165), with no type priority.
  - Clicking the upper body of a monster or NPC that shows the attack or talk cursor walks to that spot instead of attacking or talking.
  - With a ground item next to a monster, the click picks whichever feet point is nearer, where the original picks the item.
- **Fix.** In `apply_pointer_click`, use `screen_ui::cursor::selection::hover_target_for_world` (or the stored `m_SelObj` equivalent) instead of the 36 px search. Make `hover_target_for_world` apply the source order (items, NPCs, players) before distance.

**状态：已修复（2ecb3155c）**

### WORLD-03: Ctrl+left-click forced attack is missing (S2)
**状态：已修复（49aabfa13）**

- **Original.** Ctrl+left click on the ground, with nothing selected, runs `m_Spc.DoCommand(NPC_ATTACK, X, Y, GmRandom(13,14))`, or `NPC_ATTACK` while transformed (C/GameMain.cpp:736-744). `DoAttack` swings toward that point and sends `SendSpcAttack` (B/KmNpc.cpp:319-370). Players use this to attack at a position, including hitting whatever is there.
- **Remake.** There is no Ctrl branch for ground clicks; Ctrl only stops the Alt jump (cl/src/movement_sync/jump/model.rs:19-22). A Ctrl+click runs like a plain click.
- **Fix.** Add the branch in `pointer/mod.rs` before the jump check (about line 222): when Ctrl is held and nothing is selected, push the basic-attack command at `cell`, with action 13/14, or the plain attack when transformed.

### WORLD-04: A failed paid revive leaves the dead player without a revive menu (S1, verify in game)
**状态：已修复（0e0079a07）**

- **Original.** `SpcRelive` re-sends the death script after a failure (S/GameMain.cpp:20530-20586):
  - **Not enough gold:** `SendMsgToSpc("金钱不足")` followed by `SendRunScript(Spc, "\Talk\主角\主角死亡.txt")`.
  - **Arena limit (`m_ReliveTime >= 3`):** the script again, plus "比武时最多原地复活3次".

  The menu therefore always comes back, and clicks do nothing while the player is dead (C/GameMain.cpp:642-647).
- **Remake.** In the script path, sv/task_ir.rs:3669-3679 only pushes the message, and the script then ends (`Return`). `begin_source_player_death_dialogue` is called only at the moment of death (sv/session.rs:5041 and 5608). After choosing "3 → paid revive" without enough gold, the dialogue closes and nothing restarts it.

  The client has no other revive control: `UiEvent::Revive` (cl/crates/core/src/reduce.rs:1402) is never produced by the UI. The player stays dead until they relog (sv/session/lifecycle.rs:101 sets `dead = false`). Meanwhile, ground clicks are no longer blocked by a conversation and reach the walker (see WORLD-12).
- **Fix.** On `NotEnoughGold` or `ArenaLimit`, both in `task_ir.rs` (`SendCommand("复活")`) and in the typed `C2sMsg::Revive` path (sv/session.rs:16588-16630), call `begin_source_player_death_dialogue` again after the message. Add a test: a dead player with 0 gold chooses option 3.1, gets 金钱不足, and the 3-option menu is shown again.

### WORLD-05: Monsters never wander when idle (S2)

- **Original.** Every 4 s, each client picks at most one NPC within 400×300 that is standing with no target and is not a talk, item, dig or gather object. With a 1/10 chance it runs that NPC to a random free cell within ±300/±200 (`NpcRandomRun`, C/GameMain.cpp:3776-3805, called at 2545). The server accepts one such move per player every 4 s and moves the NPC (`RecvNpcRun`, S/GameMain.cpp:4259-4285). Monsters visibly drift around their area.
- **Remake.** The comment at sv/world.rs:1297-1300 says "NPCs do not patrol". There is no wander anywhere in the server or client (grep for NpcRandomRun, wander or RandomRun finds nothing). Monsters stand on their spawn cell until something aggroes them.
- **Fix.** Add a server pass in `process_idle_npcs` (sv/world.rs:1301), or in a 4 s tick beside it. For each map with players, pick one eligible NPC near a player with probability 1/10, choose a target cell with the original snap, check passability, and run the NPC there with the existing server NPC motion (npc_motion). This keeps the original's rate of at most one move per player every 4 s.

**状态：已修复（2ecb3155c）**

### WORLD-06: Minimap cursor coordinates use the wrong units and position (S2)

- **Original.** `ShowCursorPositon` and `ShowCursorPositonAll` draw "[x,y]" with x = world x / 128 and y = world y / 64, at the cursor (mouse −12, −14), only when 小地图坐标 is on and the mouse is below y = 13 (C/SmallMap.cpp:347-389). These are the units of the HUD location (Menu.cpp:352), the task log (TaskLog.cpp:276) and the "x,y" search input (×128/×64, SmallMap.cpp:645-646).
- **Remake.** It draws "x,y" with `wx/32` and `wy/32`, in the minimap's top-left corner (cl/src/screen_ui/hud/minimap/mod.rs:243-262). The numbers are 4× and 2× the original's. A player who reads a coordinate from the minimap and types it into 查询NPC坐标 walks to the wrong place.
- **Fix.** In `minimap/mod.rs:253`, use `(wx / 128.0) as i32` and `(wy / 64.0) as i32` (truncate, like the C integer division), clamp y to 0 or more, format it as `[{x},{y}]`, and draw it at the pointer offset by (−12, −14).

**状态：已修复（2ecb3155c）**

### WORLD-07: Minimap compass labels are at the wrong positions (S3)

- **Original.** `DrawDirection` puts 西 top-left, 北 top-right, 南 bottom-left and 东 bottom-right, the isometric corners (C/SmallMap.cpp:79-85).
- **Remake.** It puts 北 top-centre, 南 bottom-centre, 西 left-middle and 东 right-middle (cl/src/screen_ui/hud/minimap/mod.rs:227-241). The directions shown no longer match the map's actual orientation.
- **Fix.** Use the corner anchors (x+1, y+1), (x+w−12, y+1), (x+1, y+h−12) and (x+w−12, y+h−12), drawn top-left aligned. The original also skips these labels in panorama state 2 (DrawDirection is only called in the state 0/1 branch).

**状态：已修复**

### WORLD-08: PageUp/PageDown no longer turn the character (S3)

- **Original.** PageUp runs `Rotate(1)` and PageDown `Rotate(-1)`, each followed by `SendSpcDir` (C/GameMain.cpp:536-545). Other players see the new facing through `RecvSpcDir` (S/GameMain.cpp:1684).
- **Remake.** The keys are not bound, and a test locks that in (cl/src/game_render/input/source_key_tests.rs:72-90).
- **Fix.** Ask the user first, since the test suggests this was deliberate. To restore it, add the keys to `hotkeys.rs`: turn `Walker.facing` by one of the 8 source directions and send the stand/direction update (`AppearanceAction(0)` or the direction message) only while standing.

**状态：不修（用户决定不做 PageUp/PageDown 转向）**


### WORLD-09: Shift+right-click partner action menu is missing (S3)

- **Original.** Shift+right click on a player opens `KmPartnerMenu` with 亲热1/2, 拥抱1/2, 挑衅, 背对, 牵手1/2, 挑逗 and 情景 (C/GameMain.cpp:778-783; C/PartnerMenu.cpp:37-90). The menu has its own refusals ("只有情侣才能做此动作" and others).
- **Remake.** `right_click::popmenu` handles only Ctrl (cl/src/game_render/input/right_click/player_menu.rs:7-30). Shift+right click casts the quick skill instead.
- **Fix.** Add a Shift branch in `pointer/mod.rs:174-185` that opens the partner menu, if the remake has the pair-action feature. If not, record this as a gap for the social area.

**状态：不修（功能缺口（伙伴菜单））**


### WORLD-10: Minimap names of task and VIP NPCs come only from NPCs in view (S3)

- **Original.** `DrawName` reads `m_TaskNpc`, which is built from the current map's NPC file. It holds the NPCs named in the player's active task steps and the VIP guide NPCs, up to the player's level (C/TaskLog.cpp:395-460; C/SmallMap.cpp:304-343). A name shows wherever that NPC sits on the minimap, even far outside the view range.
- **Remake.** A name is drawn only for an `npc` entity in the current snapshot that has a task mark (cl/src/screen_ui/hud/minimap/mod.rs:209-222), so only for NPCs within the server's visibility range. Far task NPCs show no name, which defeats the purpose.
- **Fix.** Build the list from the map NPC table (`data/npcs/by_map.json`) filtered by active task step NPCs and VIP NPCs, as `npc_task_marks` already knows them, and draw from those static positions. Also apply the original's `Dy > 17 ? Dy : Dy + 12` rule for labels near the top edge.

**状态：已修复（7d1cd2160）**：名字取自地图 NPC 表中带「?」（任务步骤）或蓝「?」（VIP）标记的 NPC

### WORLD-11: The item-received line is missing, and the 物品提示/金钱提示 filters guess by text (S3)

- **Original.** `RecvSpcGetItem` logs "你得到了%s，数量：%d" only when 物品提示 is on (C/GameMain.cpp:2347-2352). 金钱提示 (`m_GoldTip`) is stored but never read, so it does nothing (original, Option.cpp:130).
- **Remake.** There is no "数量：" line anywhere. `system_log_option_allows` (cl/src/screen_ui/hud/chat/log.rs:158-185) hides any line containing "得到" when 物品提示 is off. That also hides "你得到了N经验" and other non-item lines. 金钱提示 hides lines containing "银两" or "获得金钱", words the original never uses.
- **Fix.**
  - Emit the item line when an item enters the bag from pickup or a reward. Tag it in the line data rather than matching text, and filter only that tag on 物品提示.
  - Make 金钱提示 do nothing. The original never reads it; this is an original bug, so it is not ours to fix.

**状态：已修复（7fffbb8f7）** 拾取和死亡脚本给物品时发「你得到了X，数量：N」，`S2cChat.item_receipt` 标记该行，物品提示只按标记过滤；金钱提示仍不起作用（c080da004）

### WORLD-12: Ground clicks are not blocked while vending or after the death menu closes (S3)

- **Original.** `OnMouseDown` returns while the script runs or the player is dead (C/GameMain.cpp:636-647). It refuses runs while vending (C/GameMain.cpp:728-733, "摆摊时不能行动"), and `UseQuickSkill` logs "摆摊时不能使用技能" (C/GameMain.cpp:2285-2289).
- **Remake.** `apply_pointer_click` checks only the modal, the conversation and the shop windows (pointer/mod.rs:96-118). The walker starts a local route, and the server rejects it (sv/movement.rs:56, 131), so the character rubber-bands. The held follow does check `on_sale` (held.rs:154-165).
- **Fix.** At the top of `apply_pointer_click`, return when `world.char.dead`. When `world.on_sale`, return after the stall/vending branches, so viewing other stalls still works.

**状态：已修复（2ecb3155c）**

### WORLD-13: Space picks up the nearest item, not the first in list order (S4)

- **Original.** `AutoPickItem` takes the first ground item in `m_MapItem` order (arrival order) within distance 200 (C/GameMain.cpp:2379-2391).
- **Remake.** It takes the nearest item in range (cl/src/game_render/input/pickup.rs:11-23), on purpose, "so the choice never depends on snapshot order".
- **Fix.** Optional: order by floor-item arrival (the snapshot keeps server order) and take the first one. Otherwise record it as an intentional difference.
- **状态：不修（有意差异：代码注释说明取最近物品以免依赖快照顺序，按有意改进保留）**

### WORLD-14: Arena revive-limit text differs on the typed revive path (S3)
**状态：已修复（0e0079a07）**

- **Original.** "比武时最多原地复活3次" (S/GameMain.cpp:20539).
- **Remake.** The script path (sv/task_ir.rs:3676) uses the original text. The typed `C2sMsg::Revive` path (sv/session.rs:16601) says "本场原地复活次数已用完". The other refusal texts in that block ("当前状态不能复活", "无效的复活方式", "只能由其他玩家施放复活") have no original wording.
- **Fix.** Use "比武时最多原地复活3次" in session.rs:16601, then re-show the menu (WORLD-04).

### WORLD-15: The minimap self dot is yellow, not white, and the dots are circles (S4)

- **Original.** `DrawPoint(GpSpc, 0)` draws frame 0 of `\face\坐标圆点.Img`, which is white (C/SmallMap.cpp:56,64,179-200). Every dot is a frame of that image.
- **Remake.** The self dot is a circle filled with (255,235,115) (minimap/mod.rs:166-173), and the other dots are flat circles.
- **Fix.** Draw the exported 坐标圆点 frames, and use frame 0 for self.
- **状态：已修复（90041dceb；自身点改为白色。点形状需导出的 坐标圆点.Img 帧，仓库没有该资源，形状未改）**

### WORLD-16: World-map marker fallback for maps not in the table (S4)

- **Original.** `File.GetInteger(Map, "X", 0, …)` falls back to (0,0) for a map not in WorldMap.ini. The `[Init]` section is never read (C/WorldMap.cpp:28-36).
- **Remake.** It falls back to (300,200), the `[Init]` values (hud/popups.rs:121).
- **Fix.** Use (0,0), or keep (300,200) and record it as an intentional difference.
- **状态：已修复（90041dceb）**

### WORLD-17: The "NPC not found" message is a chat line, not a message box (S4)

- **Original.** `GpGame->ShowMessage("当前地图没有您要找的NPC或者此NPC不能自动查找")` opens a modal message box (C/SmallMap.cpp:620-623).
- **Remake.** It sets `model.chat_notice` (cl/crates/core/src/reduce.rs:1448).
- **Fix.** Open the shared `Modal::Message`.
- **状态：已修复（90041dceb）**

### WORLD-18: The path-search scratch limit was raised (S4, a deliberate change against the user rule)

- **Original.** `MAX_CHANGE 32000` (B/KmMapPath.h:14). On large maps a long route can fail where the original also fails (no move).
- **Remake.** `SOURCE_PATH_MAX_CHANGE = 1_000_000` (sv/passability.rs:31-37). The comment says this fixes routes in Hangzhou. It is a deliberate fix of an original limitation, which conflicts with the user rule "original bugs are neither copied nor fixed".
- **Fix.** None in code. Ask the user whether to keep it, and record the decision.

**状态：不修（有意改动（寻路上限））**

## 3. What I could not verify

- **Casting while running.** The original `UseQuickSkill` in NPC_RUN only cuts the path to the next waypoint and does not cast (C/GameMain.cpp:2293-2298). I did not find that rule in the client dispatch (cl/src/main.rs:1020-1050; cl/src/control_state.rs:74-93) or in the server skill path. The behaviour may live in `xlqy_core::skill_targeting` or `session/skill_release`; it needs a targeted test.
- **怪物站立检测 (S/GameMain.cpp:236, 4524-4532, default on).** The original ignores hits on a monster in `NPC_STAND` whose target is the attacker, unless it is rooted or stunned. It relies on the client driving NPC state, which the server resets to Stand every pass (S/GameMain.cpp:6630). The remake's NPC AI runs on the server, so the rule's trigger has no direct equivalent. I did not check whether stuck-but-targeting monsters can be exploited across obstacles in the remake.
- **Relog of a dead player.** After relog, `restore_player_for_session` (sv/session/lifecycle.rs:101) clears `dead` but leaves life unchanged, possibly 0. I could not determine what the original `LoadPlayerData` does for life 0.
- **Map change closes trade windows.** Original `LoadMap` closes Store, Shop, ItemShop and Combined (C/GameMain.cpp:353-392). I found no equivalent close on map change in the client reducer. Whether the server or travel path already does this was not confirmed.
- **Minimap panorama (state 2).** The original uses a separate `.bmp` panorama (C/SmallMap.cpp:221-229). I did not check that the remake's state 2 uses that image or the same image scaled (`location.minimap_centered`).
- **Pet and summon follow on held-mouse repeats.** In the original, the held-mouse repeat also runs the pet and summon when they have no target (C/GameMain.cpp:2472-2478). I did not trace this in `follow_held_pointer`.
- **Round-robin loot owner who left the team.** In the original, if `m_Owen` is no longer a member, the owner does not advance (S/GameMain.cpp:5590-5600). The remake resets the owner to the first member (sv/party.rs:219-224). This edge case looks harmless and I did not report it.
- **Gameplay checks.** I ran nothing; every finding comes from reading the code.
