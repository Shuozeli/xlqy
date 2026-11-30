# Parity audit: NPCs, quests, dialogue and scripts

Read-only audit, 2026-11-22. Original: `~/projects/xlqy/xlqy2` (GameServer/Src/GameFunc.cpp has the same SHA-256 as the GameServerMySQL copy the IR compiler cites). Remake: the `xlqy-game` working tree as found. `docs/cpp-parity-code-review-2026-11-14.md` does not exist, so nothing was excluded on that basis. The remake comments cite the C++ source heavily, and most behaviour matches. The findings below are the gaps that remain.

## 1. Coverage

| Original surface | Original file | Remake location | Result |
|---|---|---|---|
| KsScript VM (Proc/Call/Let/If/EndIf/Goto/@label/Return; parse stops at the first invalid line; one statement per line) | GameServer/Src/KsScript.cpp:72-311 | data/tasks/task_ir.json (compiled), task_ir.rs VM (`source_loaded_program`, the `unsupported` truncation at ~11100) | Matches. Truncated scripts run their prefix, as the original does |
| Script commands, server (291 registered) | GameFunc.cpp:13-303 | task_ir.rs `TaskIrHost::invoke` 4461-9700 | 245 match arms. Every command that shipped scripts reach is implemented except 3 (see §3). The 14 quiz commands were removed on purpose |
| Script commands, client (89 registered) | GameClient/Src/Function.cpp:16-104 | task_ir.rs VM 10950-11100 (Choice/Input), host arms | Every command used by shipped scripts is implemented |
| Duplicate-reward guard 不能重复领取任务奖励 / DelTaskLog suppression / item-script exemption | GameMain.cpp:16480-16500, KsScript.cpp:19-21, GameFunc.cpp:1462-1470 | task_ir.rs:3870-3890 | Matches |
| KmDialog (Talk/Select): 450x120 panel at 175,300; portrait offset 112; 4 lines per page; Space/Esc/click page; Select = 3 rows chosen by hover | Dialog.cpp:18-195, Function.cpp:127-170 | client/src/screen_ui/dialogue/{view,state,keys}.rs | Matches, apart from QUEST-09 |
| KmChoice (ChoiceTitle/AddChoice/ShowChoice/GetChoice): 317x226 panel, columns 100/63/82, 确定/取消 | Choice.cpp:20-97 | dialogue/table.rs, task_ir.rs:10959-11050 | Works. Column layout is lost (QUEST-10) |
| InputValue/InputPassword/GetInput | Function.cpp (InputValue) | dialogue/view.rs `input`, task_ir.rs:11055-11090 | Matches |
| Task log (KmTaskLog): tree, 完成任务 x/y, detail, 重置/查询/提示 | TaskLog.cpp:10-365 | client/src/screen_ui/tasks/view.rs, core/src/view.rs:980-1030, session.rs:15539 (hint), reduce.rs:437-444 (reset confirm) | Partial. See QUEST-03 to QUEST-08 and QUEST-12 |
| 完成〖X〗任务的 Y notice (CheckFinish) | TaskLog.cpp:466-522; GameClient GameMain.cpp:1780-1784, 2855-2860 | none | Missing (QUEST-07) |
| NPC task marks (叹号/问号/蓝问号) | TaskLog.cpp:525-606 | server/crates/server/src/npc_task_marks/, docs/npc-task-marks.md | Implemented. Checked through the doc, which records the known differences |
| 任务查询 (KmSearchTask) | SearchTask.cpp:24-125 | tasks/query.rs, core/src/task_query/projection.rs | Matches (all TaskNPC.ini rows, 0xfff0 colour for accepted tasks, 自动寻找) |
| NPC search (KmSearchNpc): current-map .npc, 行为==0, X/128 Y/64 | SearchNpc.cpp:93-128 | client/src/screen_ui/npc_search/ | Present. Layout not checked line by line |
| Action menu (10 emotes, 1 s throttle, the three refusal messages) | ActionMenu.cpp:25-110 | core/src/appearance_action, action_feedback/wording/world.rs:10-12 | Matches |
| Quiz (Question.cpp, SendQuestion*) | Question.cpp | task_ir.rs:9781-9810 (`REMOVED_QUIZ_HOSTS`, 知识问答活动已取消) | Removed on purpose, n/a |
| Minute script (每分钟脚本: AddExpToAll, boss waves) | Task/自动运行/每分钟脚本.txt | world/source_activity_minute/, world.rs:13697 | Ported by hand. AddExpToAll is covered there |
| Web companion dialogue / task tab | n/a | web-companion/src/ui/overlays/DialogueModal.tsx, ui/tasks/TasksPanel.tsx | Reduced feature set (QUEST-11) |

## 2. Findings

### QUEST-01 — S2 — A failed script host step shows "对话响应无效" and loops on the same node; a reward with a full bag is refused
- **Original:** `GiveItem` / `GiveTaskItem` always succeed. `AddSpcItem` puts the item on `m_PickItem` and sends it to the client (GameMain.cpp:7832-7856), and a full bag leaves it on the cursor. The reward script finishes and the task completes. There is no "invalid response" state.
- **Remake:** `GiveItem` uses `receive_source_item_to_bag` → `add_to_bag`, which returns `inventory-full` (task_ir.rs:8359-8380, inventory.rs:381-410). The error rolls back the whole script transaction (test `selected_mirror_reward_rejects_a_full_bag_without_consuming_or_granting`, task_ir.rs:28861-28890). That part is safe. However, the response handler then tells the player `对话响应无效，请使用当前显示的选项` and sends the same node again (session.rs:20929-20951). The player is never told the bag is full, and clicking again gives the same result. The same message appears for any host `bail!`, for example the unimplemented commands at task_ir.rs:9694-9698.
- **Fix:** In session.rs ~20929, map typed host failures to a player message such as `背包已满，请整理背包后再来` and close the dialogue or allow cancel, instead of offering a retry. Alternatively, route script grants through `receive_source_item` (inventory.rs:419+), which already models the original cursor/pick overflow. The `TalkToNpc` start path (session.rs:21314+) needs the same check (not verified).

**状态：已修复（0e0079a07）**

### QUEST-02 — S3 — `GetRedPlayer` / `GotoRedPlayer` / `PrisonRedPlayer` are not implemented
- **Original:** GameFunc.cpp:166-169. Used by `Task/特殊道具/通缉流放符.txt` and `红名传送符.txt`, reached from `Talk/主角/{通缉流放符,红名传送符}.txt` after InputValue.
- **Remake:** There is no host arm, so the call hits the `unimplemented authoritative task host` bail (task_ir.rs:9694) and then QUEST-01. The items exist in `xlqy3/data/items/catalogue.json` with their scripts, but `data/items/shops.json` does not sell them, so only a GM grant can reach this. `RecallRedPlayer` (红名召唤符) is implemented (task_ir.rs:6547).
- **Fix:** Implement the three commands next to `RecallRedPlayer`, or remove the two items from the catalogue.

**状态：不修（功能缺口（红名玩家脚本命令））**


### QUEST-03 — S3 — The task log tree drops the 层次 hierarchy
- **Original:** Each task's `[层次]` keys add nested parent nodes under 未完成/已完成 before the 类型 node (TaskLog.cpp:175-186). For example, 主线任务 → 第一章 → type → task.
- **Remake:** 96 tasks have a hierarchy (69 with depth 2, per the `hierarchy_depths` summary in data/tasks/task_presentation.json). `task_objectives.rs` `SourceTask` (lines 38-45) does not read it, the snapshot sends only `task_type` (client/crates/wire/src/decode/task_log.rs:81), and the view has a single category level (client/src/screen_ui/tasks/view.rs:117-138). The main story chapters therefore do not appear as tree levels.
- **Fix:** Load `hierarchy` in task_objectives.rs, add it to `TaskLifecycleRecord` and the FlatBuffers schema, and render the nested rows in view.rs.

**状态：已修复（0e0079a07）**

### QUEST-04 — S3 — Task order and category grouping differ
- **Original:** Rows follow the `m_IniFile` section order, which is the order of the task-log records. `FindItem` merges every task of the same 类型 under one node (TaskLog.cpp:156, 189-200).
- **Remake:** Records come from a `BTreeMap` sorted by task id (task_state.rs:941; shared models.rs:696). view.rs:128 starts a new category heading every time the category changes between neighbouring rows, so one 类型 can appear several times and the order is alphabetical by id. `source_log_order` already exists (task_state.rs:952-962) but the client does not use it.
- **Fix:** Order the records by `source_log_order` (wire task_log.rs or core view.rs:980), then group by category, keeping the first time each one appears.

**状态：已修复（0e0079a07）**

### QUEST-05 — S3 — Steps with several NPCs lose their clickable links
- **Original:** For each `Npc1..NpcN` placed on the current map, the detail shows `<HL=0>name</HL>[X/128,Y/64]` on its own line, and clicking it auto-paths there (TaskLog.cpp:259-279, 68-76).
- **Remake:** The wire decoder joins the names with `、` (wire/src/decode/task_log.rs:82-85). `project_task_npc_links` then trims and matches the whole joined string against one placement (core/src/task_npc_links/projection.rs:31-46), so it never matches. The panel falls back to plain `相关人物：A、B` with no link (view.rs:300-309). This affects 184 steps in task_presentation.json, for example 【八仙】手足情深 and 【八仙】洞宾指剑.
- **Fix:** Keep `npc_names` as a `Vec` in `Quest`, call `project_task_npc_links` once per name, and draw one link per line.

**状态：已修复（0e0079a07）**

### QUEST-06 — S3 — Time-limited steps do not show 剩余时间
- **Original:** If a step has `时间`, the detail shows `剩余时间：N 秒`, green while time remains and red at 0. The value is `时间` minus the seconds since `T<task>` (TaskLog.cpp:281-300).
- **Remake:** There is no remaining-time line. The timer objective is drawn like any other objective, from `snapshot_records_at` (task_objectives.rs:1344-1350), as `task (elapsed / 900) (未完成)`. It shows elapsed time rather than remaining time and is only refreshed by a snapshot. This affects 4 steps: 渡仙之法 #2, 渡魔之法 #2, 百炼真魔 #4 and 羽化飞升 #4 (the 飞升 chain).
- **Fix:** In tasks/view.rs, render `kind == Timer` objectives as `剩余时间：{max(required-progress,0)} 秒` with the original colours, counting down on the client from the snapshot `timers` deadline.

**状态：已修复（0e0079a07）**

### QUEST-07 — S3 — The requirement-met notice is missing
- **Original:** `KmTaskLog::CheckFinish` (TaskLog.cpp:466-522) runs on every item gain (NM_SPC_GET_ITEM) and every task-var change (NM_TASK_VAR) (GameClient GameMain.cpp:1780-1784, 2855-2860). When a requirement count is reached it logs `完成〖任务〗任务的 X ` once per requirement. This is how players learn they have collected enough and can return to the NPC.
- **Remake:** No equivalent exists. A search for `任务的` and `完成〖` across server and client finds nothing.
- **Fix:** Emit a system message when an objective first becomes complete. Either the server does it on the objective false→true transition in task_objectives.rs, or the client diffs `objectives[].complete` between snapshots.

**状态：已修复（7d1cd2160）**

### QUEST-08 — S4 — Task detail and tree presentation differ in details
- **任务要求：** The heading is always drawn (view.rs:292). The original draws it only when the step has 任务要求 text (TaskLog.cpp:251-256).
- **Colours, original:** Title (200,200,100). Headings (10,200,250). Requirement lines (200,100,100) when incomplete and (100,200,100) when complete, with ` (完成)` / ` (未完成)` outside the colour span (TaskLog.cpp:244-333). Tree groups are white, 类型 nodes (10,255,255), unfinished tasks (255,255,10) and finished tasks (10,255,10) (TaskLog.cpp:153-198).
- **Colours, remake:** (236,200,110) and YELLOW headings, (240,92,72) / (10,250,200) requirement lines, and tree colours (236,200,110) / (229,221,188) / (150,210,130) (view.rs:219, 267-269, 290-357).
- **Invented text:** The remake adds a `奖励：经验{}、仙币{}` fallback that does not exist in the original (view.rs:345-352).
- **Tree row height:** 15 px × 7 rows in the remake (view.rs:140-141). The original `m_LineHeight` is 14 (TaskLog.cpp:121).
- **Fix:** Edit client/src/screen_ui/tasks/view.rs.

**状态：不修（仅显示细节差异）**


### QUEST-09 — S4 — The Select dialogue shows the first option as preselected
- **Original:** `SelectItem` sets `m_ItemSel = 0` whenever the mouse is not over a row, so nothing is highlighted until the player hovers (Dialog.cpp:162-176).
- **Remake:** `state.selected` defaults to 0 and stays set after the mouse leaves, and the highlight is drawn from it (dialogue/view.rs:66-80). Keyboard confirmation still requires a hover (line 83), so this is visual only.
- **Fix:** Highlight only while `response.hovered()`.
- **状态：已修复（90041dceb）**

### QUEST-10 — S4 — Choice tables lose their column layout
- **Original:** `KmChoice` lists 3 columns at widths 100/63/82 (Choice.cpp:49-52; `AddChoice` takes 3 strings).
- **Remake:** `DialogueChoice::display_text` joins the non-empty columns with one space (client/crates/core/src/dialogue/mod.rs:58-67), and table.rs draws that single string, so the tables used by 58 client scripts (1,107 `AddChoice` calls) are misaligned.
- **Fix:** In dialogue/table.rs, paint `choice.columns[i]` at x + 0/100/163 when columns are present.
- **状态：已修复（90041dceb）**

### QUEST-11 — S3 (web) / S4 — The web companion lacks task-log actions
- **Task tab:** web-companion/src/ui/tasks/TasksPanel.tsx has no 重置, 提示 or 自动寻找, either on query rows or on task NPCs.
- **Dialogue:** DialogueModal.tsx `结束对话` sends `endtalk` → `Close` on a Select (client/crates/app/src/command/dialogue.rs:36-39). The original Select cannot be dismissed (Dialog.cpp:181-193).
- **Fix:** Add the actions to TasksPanel, or record the reduced scope as a deliberate decision.

**状态：不修（网页伴侣功能缺口）**


### QUEST-12 — S4 — A completed task's detail keeps its last active step text
- **Original:** `ShowIntro` reads the section numbered by the current `完成` value (TaskLog.cpp:236-350). For a finished task that is the terminal section, usually empty, so mostly only the title shows.
- **Remake:** `sync_presentations` only refreshes Active records (task_objectives.rs:344-358), so finished tasks keep the last step's requirement, reward and NPC text. Not verified at runtime.
- **状态：已修复（7b714bc6e）**

### QUEST-13 — original bug, n/a (policy note) — The remake repairs bugs in shipped scripts
- The `DelTaskVar` arm adds extra deletions that are not in the original scripts (task_ir.rs:7604-7637):
  - `古迹驱鬼奖励`: the remake also deletes the task log.
  - `豹众为寇奖励`: the remake also deletes the 影豹 and 花斑豹 kill counters.
  - `行者之路奖励`: the remake also deletes the 白猪妖, 黑猪妖 and 黑狼妖 kill counters.
- Under the user's "neither copy nor fix" rule these repairs are a deviation. They are listed for a decision, not for action.

**状态：不修（决定：保留这些脚本修补，避免任务变量残留卡任务）**

## 3. Script command table

The counts are scripts in task_ir.json whose call is reachable by the source VM. Only exceptions are listed here. All the other commands from both tables are implemented. The full per-command list was generated to scratchpad/npcq/cmd_table.md.

| command | scripts | status |
|---|---|---|
| GetRedPlayer | 1 (特殊道具/通缉流放符) | MISSING → bail (QUEST-02) |
| PrisonRedPlayer | 1 (特殊道具/通缉流放符) | MISSING → bail (QUEST-02) |
| GotoRedPlayer | 1 (特殊道具/红名传送符) | MISSING → bail (QUEST-02) |
| AddExpToAll | 3 (自动运行/每分钟脚本 + 2 inactive 原始文件) | not an IR host. 每分钟脚本 20:00-22:00 +100 is ported by hand (world.rs:13697, source_activity_minute/events.rs). OK |
| SendQuestion, SendQuestionToAll, Get/Add/SetQuestNum, Get/SetRightNum, Get/SetQuestGame, Check/TakeQuestGold, GiveQuestExp/Numen/Gold | 2-4 each | removed with the quiz (intentional, task_ir.rs:9781-9810) |
| Typos/unregistered in source: Retrun×5, Talk (server)×3, GetQuestion×2, SendScript, TaskItem, TalkItem, AddFrame, FreeValentine, AddGolden, Endroc, ClearSpcKillNum, GiveGoldToTeam, GetVip, return; client: LoadMap, [属性] | 1 each | original bug, n/a. These truncate the script at parse time in the original too, and the remake reproduces that (`source-vm-truncated`) |
| 41 server + 15 client registered commands with no reachable use (e.g. CompPassword, GotoMap, OpenCombin, DoubleExp, ClearTaskVar, HourOfDay, SysMsg, PlaySound, ShowSkill, ChangeArea, GoldCharge, RunTeamScript) | 0 | not implemented, unused, n/a |

Commands whose semantics were checked against the C++: GiveItem, TakeItem (stack ≥ Num, single stack, skips the item in use), GetItem, GiveGold/AddGold/TakeGold (reward ledger, clamping), AddExp, SetTaskLog/DeleTaskLog/DelTaskLog/GetTaskLog, SetTaskVar/DelTaskVar, RunTask/RunScript handoff, Talk/Select/GetSelection, ChoiceTitle/AddChoice/ShowChoice/GetChoice, InputValue/GetInput, FadeIn/FadeOut. All match apart from QUEST-01 and QUEST-13.

## 4. Not verified
- The error path when a dialogue starts with a failing script (`TalkToNpc`, session.rs:21314+). Only the response path was read.
- Server-side page splitting of dialogue text: 4 lines at widths 310/422, 499-byte cap, `主角` portrait/name substitution. The client matches the geometry, but the server presentation builder was not read.
- Most of the 245 host arms. Only the commands listed above were compared line by line.
- death_scripts.rs (monster death scripts) and session dialogue edge cases such as moving away, dying mid-dialogue, or opening a second NPC.
- SearchNpc pixel layout, Menu.cpp `DrawSelNpc` (the selected-NPC name `%s[%d级]` and HP bar), and NPC task-mark rendering. The marks were checked only through docs/npc-task-marks.md.
- No runtime run: nothing was launched and no E2E was executed, so all of this is static evidence.
