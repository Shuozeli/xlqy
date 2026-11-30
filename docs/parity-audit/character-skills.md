# Parity audit: 角色、技能、HUD 与挂机助手

- **Scope:** a read-only audit of the 2026-11-22 working tree.
- **Original:** `original/GameClient/Src/{State,SeeState,Skill,Status,Assistant,Option,Title}.cpp`, plus `GameServer/Src/{GameMain,KsSpc,KsSkill,KsSkillList}.cpp` and `xlqy-assets-current/Usr/GameServer/GameServer.inc`.
- **Remake:** `xlqy-game/` (REM below).
- **Paths:** ORIG-C = `original/GameClient/Src`, ORIG-S = `original/GameServer/Src`.
- **Earlier review:** `docs/cpp-parity-code-review-2026-11-14.md` is no longer in the tree; its 68 items were fixed in b76947121.
- **Not re-reported (deliberate or already fixed):**
  - The 2026-11-20 skill-window fixes: tab counts, add-point flash, notices and tooltip order. I re-checked the 下级简介 rules (`client/src/screen_ui/skills/hint.rs:85-99` matches `Skill.cpp:323-340, 421-442`).
  - 洗点 keeps the free rank 1 (adc04b01d).
  - 飞升 grants rank 1 (af93a3d1d).
  - AFK quests, the starter pack and 切磋/仇杀.
  - The 200-slot bag and the 10,000 stack limit.

## Coverage

| Original area | Original evidence | Remake evidence | Result |
|---|---|---|---|
| State window: layout and coordinates | State.cpp:96-192 | client/src/screen_ui/character/layout.rs:1-57 (absolute = local+18) | match |
| State: name, profession, exp `cur/need` (class≥4 table), numen, `fame[PK：honor]`, rank text, 配偶/情侣, 花名 仙子/使者, 师傅/徒弟 | State.cpp:213-290 | character/model.rs:15-59, 99-130; core/src/experience.rs:10-24 | match, except the title path (CHAR-07); rank is always 0 (CHAR-09) |
| State: wuxing pair, six atk/def pairs, 命中/闪避, life/thew/mana pairs | State.cpp:291-366 | model.rs:69-89 | match |
| State: +1 / Ctrl+5 add, green `+N`, red `-N` potential, 确定 sends 4 UsePoint, 取消 clears | State.cpp:11-52, 377-446 | character/view.rs:88-124, 268-293; core/src/reduce.rs:383-393 | match |
| State: portrait ◀▶ (0..50 wrap, 1 s throttle, 头像 command) | State.cpp:54-74 | view.rs:46-65; reduce.rs:56, 394 | throttle missing (CHAR-19) |
| SeeState (看属性) window fields | SeeState.cpp:112-228 | client/src/screen_ui/social/view.rs:800-990 | fields match; reachable only for party members (CHAR-04) |
| Status HUD: 18 buttons, hints, hotkeys | Status.cpp:237-330; GameMain.cpp:396-540 | hud/action_buttons.rs:200-276; game_render/input/hotkeys.rs | match, except mount hint (CHAR-20) and PageUp/PageDown (CHAR-23) |
| Quick items 1-5 and F1-F10 labels, ITEM_FOOD gate, right-click use | Status.cpp:382-454 | hud/bottom.rs:92-267; server inventory.rs:350 | match |
| Quick skill drop rules (level 0, passive) | Status.cpp:456-499 | server skills.rs:2291-2329 | level 0 matches; passive wording differs (CHAR-21) |
| Exp bar position and percent | Status.cpp:782-809 | hud/model.rs:205-221; core/experience.rs:29-39 | match |
| Cast-preparation bar | Status.cpp:349-366, 744-780 | hud/cast.rs:6-80 | match |
| Chat send rules | Status.cpp:556-742 | core/reduce.rs:1211-1530; server world.rs:3784-3787 | interval, repeat and channel toggles match; level-refusal text differs (CHAR-16); slash commands missing (CHAR-22) |
| Skill window: tabs, pick/add-point refusals, 下级简介 | Skill.cpp:113-179, 241-401, 403-1111 | core/skill_view.rs:130-141; screen_ui/skills/hint.rs | match (audited 2026-11-20, re-checked) |
| Option window: 25 checkboxes, 窗口/全屏 | Option.cpp:182-320 | core/model.rs:60-107; screen_ui/system/view.rs:87-93 | match. 交易开关, 遮罩透明显示, 自动吃药开关 and 透明显示地图 are no-ops in both. |
| Title.cpp | Title.cpp:14-32 (only the pre-game screen container and modal box) | session/* screens | not a 称号 system; nothing to compare |
| Attribute formulas (GetSpcState) and initial stats | ORIG-S GameMain.cpp:5125-5492; GameServer.inc:55-71 | shared/formulas.rs:256-383; equipment.rs:469-615; effects.rs:330-470; db.rs:1452-1456 | match, except CHAR-05 and CHAR-06 |
| UsePoint handler | GameMain.cpp:5850-5876 | session.rs:19646-19683 | match; the remake adds messages (CHAR-28) |
| Level-up curve, caps, points, heal | GameMain.cpp:6719-6777; KsSpc GetLevelExp | formulas.rs:121-216 | match, except CHAR-02 and CHAR-08 |
| Kill exp, team, partner, pet, numen | GameMain.cpp:14300-14410 | combat.rs:2016-2200; pets.rs:343-367 | ×10 mode missing (CHAR-01); per-share minimum (CHAR-18) |
| Skill learn / upgrade / costs / cooldowns | GameMain.cpp:13755-13790; blade2 KmSkill.cpp | skills.rs:2347-2440; task_ir.rs:9321 | match, except CHAR-10 |
| Regen (sit, food, 心法, 花名/结婚 aura) | GameMain.cpp:11780-12005 | effects.rs:1225-1300; social.rs:370-392 | match |
| Ascension (飞升) | GameMain.cpp:18163-18202 | ascension.rs:51-95 | match (free stage skills are deliberate) |
| Death penalty and revive | GameMain.cpp:4891-5100, 6212-6289, 20530-20590 | death.rs; session.rs:16480-16680 | match, except CHAR-12 |
| 仙侣助手: defaults, MainLoop/OnNormal order, every Auto* routine | Assistant.cpp:55-2205; Assistant.dfm | client/src/assistant/**; server assistant/**, session/assistant_*/** | match (all 32 constants in tools/parity_audit/assistant.py), except CHAR-13/14/15/17/24/25/26/27 |

## Findings

The list is ordered by severity. There are no S1 findings.

### CHAR-01: the shipped 十倍经验 mode (×10 kill EXP) is not implemented. S2
- **Original:**
  - `ORIG-S GameMain.cpp:214` reads `[Init] 双倍经验模式` into `m_DoubleExp`.
  - The shipped `GameServer.inc:9` sets `双倍经验模式=1`.
  - `AddSpcFightExp`, `GameMain.cpp:14362-14367`, raises the award to at least 1, then multiplies by 10 when `m_DoubleExp` is set, then applies the ×2/×3 character flags.
  - The GM command `/dbexp` (`GameMain.cpp:16793-16803`) toggles the mode and broadcasts 「十倍经验活动已经开始/结束」.
- **Remake:**
  - Kill rewards apply only `source_flags::combat_exp` and the event calendar: `server/crates/server/src/combat.rs:2016-2160`, `source_flags.rs:108-116`.
  - No config key, no ×10 factor, no `/dbexp`. I grepped for `双倍经验模式` and `十倍` and found nothing.
  - Net effect: kill EXP is 1/10 of the shipped original. Nothing documents this, and the docs do mention per-stage exp caps.
- **Fix:** load `双倍经验模式` from the world config and apply ×10 in `combat.rs`, after the minimum and before `combat_exp`. If 1/10 is intended, record that decision in `docs/new-character-starter-pack.md`.

**状态：不修（决定：击杀经验保持现值，不开十倍经验模式）**


### CHAR-02: the free 生活 rank 1 uses up the per-level 生活点 allowance. S2
- **Original:** `GameMain.cpp:6749` grants `m_LivePoint++` only while `m_LivePoint + m_TotalPoint[3] < m_Level`. A new character has spent nothing, so it gets 1 生活点 per level.
- **Remake:**
  - `server/crates/shared/src/formulas.rs:202` uses the same gate.
  - But `starter_pack/skills.rs:28-51` sets all 13 生活 skills to rank 1 for free.
  - `refresh_source_total_points` (`skills.rs:2195-2209`) then counts those 13 ranks in `source_total_points[3]`.
  - Result: a new character gets no 生活点 from level 2 until about level 15, and stays 13 points behind the original for life.
- **Fix:** in `formulas.rs:202`, exclude the free rank of each life skill from `source_total_points[3]`, or track the free ranks separately.
- **状态：已修复（95d894ea1）**

### CHAR-03: ResetLivePoint (洗生活技能点) refunds the free rank and drops the skill to rank 0. S2
- **Original:** `GameMain.cpp:8469-8486` does `m_LivePoint += m_Level` and sets the level to 0. That is correct there, because the original has no free ranks.
- **Remake:**
  - `task_ir.rs:9222-9231` does the same full refund.
  - This contradicts the 2026-11-20 rule that the free rank is never refundable (`task_ir.rs:4281-4283`).
  - adc04b01d fixed only `ResetFightPoint`.
  - Result: every 洗生活点 script (`Task/杭州城/洗生活技能点.txt`, `Task/洗点/生活/*`) gives +1 生活点 per skill and deletes the gifted rank.
- **Fix:** in the `ResetLivePoint` arm, refund `level-1` and keep rank 1 (`FREE_SKILL_RANK`). Decide this together with CHAR-02.
- **状态：已修复（95d894ea1）**

### CHAR-04: 看属性 / 看装备 only works on party members, so the player-menu 属性/装备 items do nothing. S2
- **Original:**
  - `ORIG-S GameMain.cpp:8829-8832, 9483-9493`: SeeState looks up any player on the same map, with no team check.
  - The client sends the command from the player popup menu (`PopMenu.cpp:67-71`), the nearby list (`MpcList.cpp:70-81`) and the team window (`Team.cpp:76`).
- **Remake:**
  - The player menu offers 属性/装备 (`client/crates/core/src/player_menu/model.rs:31-34`).
  - The only server path is `TeamControlKind::InspectAttributes/InspectEquipment` (`server/crates/server/src/session.rs:20271-20287`). It returns `None` unless `party.contains(target)`, with no reply or message.
- **Fix:** in `session.rs:20281-20283`, relax the check to same map and online. Keep the existing details gate (GM, partner or 天眼符), which already matches (`session/projection.rs:55-62` vs `GameMain.cpp:6314-6316`).
- **状态：已修复（f99c407b0）**

### CHAR-05: the 结婚礼服 speed clamp is missing. S2
- **Original:** `GameMain.cpp:5480-5482` sets `if (m_Cloth >= 2048) m_Speed = 2;` after the speed buffs, so the wedding outfit (body 8) always walks at speed 2.
- **Remake:** `effects.rs:240-247` (`effective_player_speed`) and `mounts.rs:152-174` have no clamp. The outfit itself exists (`equipment.rs:404-419`).
- **Fix:** in `effects::effective_player_speed`, return 2 when `cloth_appearance >> 8 >= 8`.

**状态：已修复（2ecb3155c）**

### CHAR-06: 命中率 / 闪避率 skill effects change combat in the remake but were dead values in the original. S2 (decision needed; the original looks like a bug)
- **Original:**
  - `SetSpcStateEffect` writes `m_Effect[EFFECT_ACCURACY/DODGE]` (`GameMain.cpp:2141-2156, 2189-2195`).
  - Nothing reads them: GetSpcState (`5280-5291`) and GetAttackLife use only `m_Accuracy - m_Dodge`.
- **Remake:** `effects.rs:438-439` adds `VALUE_ACCURACY/VALUE_DODGE` to accuracy and dodge. NPC and summon hit code adds them too (`combat.rs:216, 265, 328-331, 462, 497-500, 537`).
- Under the user's rule, an original bug is neither copied nor fixed. This one has effectively been fixed.
- **Fix:** either remove the two terms (back to the original numbers) or record the decision. The skill tooltips (Skill.cpp:493-506) advertise 提高命中率 %, so players expect an effect.

**状态：不修（决定：保留命中/闪避效果）**


### CHAR-07: the own character panel ignores the 仙/魔 path, so 魔-path players see 剑仙/地仙/天仙/神仙. S3
- **Original:** `State.cpp:217-227` uses `Title1` (剑侠, 剑仙, 地仙, 天仙, 神仙) when `m_Action == 1`, else `Title2` (剑侠, 剑魔, 地魔, 天魔, 神魔).
- **Remake:**
  - `client/src/screen_ui/character/model.rs:118-126` always uses the 仙 list.
  - `CharSnap` (`client/crates/core/src/world.rs:85-130`) has no path field, although `S2cStateUpdate` carries `asc_path` (`server/crates/shared/src/encode.rs:1772, 1806`).
  - The 看属性 window does this correctly (`social/view.rs:993-998`, path==2 → 魔).
- **Fix:** decode `asc_path` into `CharSnap`, pass it through `CharacterView` (`core/src/view.rs:402-460`), and reuse the social `ascension_title(class, path)` helper.

**状态：已修复（2ecb3155c）**

### CHAR-08: the 「恭喜『X』升到了N级」 broadcast is missing on most level-up paths. S3
- **Original:** `GameMain.cpp:6773-6775` sends it on every level-up, whatever the EXP source.
- **Remake:**
  - It is sent only on actor kill (`session.rs:3419`), summon kill (`6074`) and global exp (`7320`).
  - It is not sent on team, partner or apprentice share (`9301-9307`), rebound kill (`5203-5210`), task AddExp (`7186-7190`), item use such as 经验丹 (`23684-23690`), or the auto-exp tick (around `4175`).
  - The team member-level refresh (orig 6770-6771) is only done at `7309`.
- **Fix:** send the text and the team refresh from one shared level-up helper, next to `level_effect::publish_player_level_effect`.

**状态：已修复（2ecb3155c）**

### CHAR-09: 全区排名 is never computed, so the panel always shows 没有排名. S3
- **Original:** `GameMain.cpp:7811-7822` (`QueryTop1000`) and `17153-17154` set `m_Rank`, which `SendSeeState` sends (`6311`). The State panel shows 全区第N名.
- **Remake:** `player.rank` is only ever set to 0 (`db.rs:1498`).
- **Fix:** compute the level rank at login and save, using the ordering from `ranking.rs` (player_metric category 0).

**状态：已修复（2ecb3155c）**

### CHAR-10: learning a skill gives no 「你学会了『%s』技能」 message. S3
- **Original:** `GameMain.cpp:13755-13757`.
- **Remake:** `task_ir.rs:9321-9326` learns the skill silently. The string does not appear anywhere in the tree.
- **Fix:** send a private system message on Ok in `task_ir.rs:9322`.

**状态：已修复（2ecb3155c）**

### CHAR-11: the boss kill notice 「『NPC』被『玩家』杀死了」 is missing. S3
- **Original:** `GameMain.cpp:14332-14336` sends it nearby for each top-damage owner when `Npc->m_Class > 1`.
- **Remake:** nothing in `combat.rs:1951-2330`.
- **Fix:** push a SYSTEM chat event in the kill publication when `source_class > 1`.

**状态：已修复（2ecb3155c）**

### CHAR-12: the arena revive-limit text differs, and failed revives do not reopen the death dialogue. S3
- **Original:** `GameMain.cpp:20535-20541` sends 「比武时最多原地复活3次」 and re-runs `\Talk\主角\主角死亡.txt`. The 金钱不足 branches (`20555-20558, 20570-20573`) also re-run it.
- **Remake:** `session.rs:16600-16601` sends 「本场原地复活次数已用完」, and no failure branch reopens the dialogue.
- **Fix:** restore the original text and re-send the death dialogue on every failure.

**状态：已修复（0e0079a07）**

### CHAR-13: the 兑换助手 walk never mounts or dismounts. S3
- **Original:** `Assistant.cpp:963-974` `AutoMove` calls AutoMount before DoRun, and GetDownMount if the run does not start. It is used by `AutoSwapItem` (`:772, :789, :805`).
- **Remake:** `server/crates/server/src/session/assistant_exchange/mod.rs:349-479` sends a plain `Run` (`:444`). It has no `auto_mount` and no stand or dismount on failure. Normal roaming does this correctly (`session/assistant_motion/roaming.rs:132-155`).
- **Fix:** reuse the roaming remount, and the stand plus dismount from `assistant_control/transaction.rs:60-61`.

**状态：已修复（2ecb3155c）**

### CHAR-14: the 效率保护 explanation label is missing. S3
- **Original:** `Assistant.dfm:1083-1089` has Label3 at (152,277): 「秒没有移动或有效行动则自动使用随机传送符」.
- **Remake:** `client/src/screen_ui/assistant/protection/view.rs:224-253` draws only the checkbox and the interval box.
- **Fix:** paint the label there.

**状态：已修复（7d1cd2160）**

### CHAR-15: starting the assistant no longer blocks client RunTask scripts (m_bRunTask). S3 (product decision)
- **Original:**
  - Start and stop set and clear `GpScript->m_bRunTask` (`Assistant.cpp:63, 71`).
  - `Function.cpp:528-532` refuses RunTask while the flag is set.
  - `GameMain.cpp:2560-2565` skips the 60 s reset while the assistant runs.
  - Only the server's 「脚本结束」 clears it.
- **Remake:** has no equivalent. `task_ir.rs:2967-3023` always runs the handoff.
- **Fix (if wanted):** a per-session run-task lock, set on assistant start and cleared when a server script completes.

**状态：不修（产品决定，不改助手与脚本互斥）**


### CHAR-16: the world/region chat level refusals show the server text, not the original client text. S3
- **Original (client):** `Status.cpp:619-635` shows 「20级以下不能使用世界频道发言」 and 「10级以下不能使用区域频道发言」 before sending. The client blocked first, so players never saw the server text (`ORIG-S GameMain.cpp:3397, 3454`, 「…公聊频道」).
- **Remake:** has no client check. The server replies 「20级以下不能使用公聊频道」 / 「10级以下不能使用区域频道」 (`server/crates/server/src/world.rs:3784-3787`).
- **Fix:** add the level checks, with the client wording, to `chat_send_refusal` in `client/crates/core/src/reduce.rs:1507-1530`, after the repeat check (source order).

**状态：已修复（7d1cd2160）**

### CHAR-17: the web-companion 助手 panel is much thinner than the original form. S3 (companion only)
- **Missing statistics:** `client/crates/web-facade/src/projection/play.rs:167-175` shows only 时长/击杀/经验/死亡/拾取. It lacks the rest of UpdateStat (`Assistant.cpp:2058-2093`): 元神, hourly averages, 采集/挖矿/剥取 counts, the item and kill lists, and 刷新/重置.
- **Missing pages:** 物品, 任务, 学习, 兑换 and 读取/保存.
- **Misleading text:** `web-companion/src/ui/assistant/AssistantPanel.tsx:92-95` says settings are locked while running. The original allowed applying while running (`Assistant.cpp:33-38`), and so does the remake editor (`client/crates/wire/src/assistant_editor/lifecycle.rs:121-123`).
- **Wrong run state:** `play.rs:178` uses `run_checkbox_checked`, so an exchange started from idle shows 开始挂机.
- **Fix:** in `web-facade/src/projection/play.rs` and `web-companion/src/ui/assistant/*`.

**状态：不修（网页伴侣功能缺口，不在 bug 范围）**


### CHAR-18: the per-award minimum of 1 EXP is lost when kill shares are summed. S4
- **Original:** every AddSpcFightExp call raises the award to at least 1, then ×10 under CHAR-01 (`GameMain.cpp:14363-14364`). The pet minimum is per call (`14354-14355`).
- **Remake:** `combat.rs:2027-2049` sums the shares and calls add_exp only when the sum is above 0. The pet share is computed once (`pets.rs:343-367`).
- **Fix:** apply `max(1)` per valid share.
- **状态：已修复（7b714bc6e）**

### CHAR-19: portrait ◀▶ has no 1-second throttle. S4
- **Original:** `State.cpp:56-58, 67-69` (`Timer.Passed(1000)`).
- **Remake:** `client/src/screen_ui/character/view.rs:46-65` and `core/src/reduce.rs:56, 394` send 头像 on every click.
- **Fix:** add a 1000 ms gate in the reducer.
- **状态：已修复（90041dceb）**

### CHAR-20: the mount button tooltip changes to 「下坐骑[Q]」. S4
- **Original:** the hint is always 「坐骑[Q]」 (`Status.cpp:271`). The button and Q both call GetDownMount, which toggles (`GameMain.cpp:3694-3766`).
- **Remake:** `client/src/screen_ui/hud/action_buttons.rs:206-207` swaps the text when mounted.
- **Fix:** always show 坐骑[Q].
- **状态：已修复（90041dceb）**

### CHAR-21: dropping a passive skill on the quick bar gives the wrong text. S4
- **Original:** `Status.cpp:474-477` logs 「被动技能不能放到这里」 to the system log. Life skills are not rejected there.
- **Remake:** `server/crates/server/src/skills.rs:2314-2316` returns `passive-skill-not-castable`, which maps to 「被动技能加点后直接起效，不必拿起使用」 (`core/src/action_feedback/wording/combat.rs:21`). Life skills are rejected with `life-skill-requires-operation`.
- This is mostly unreachable, because the skill window already refuses to pick passive and life skills (`core/src/skill_view.rs:130-141`).
- **Fix:** add a quick-bar-specific reason that maps to 「被动技能不能放到这里」.
- **状态：已修复（7b714bc6e）**

### CHAR-22: the chat slash commands are missing. S4
- **Original:** `Status.cpp:721-742`.
  - `/占用内存` prints 「系统内存占用：N KB」.
  - `/解散帮派` calls `GpMenpai->Dismiss()`.
  - `/删除好友` deletes the friend named in the NameBox.
- **Remake:** no `/` parsing in `core/src/reduce.rs`. These lines would be sent as plain chat.
- **Fix:** parse the two gameplay commands in the chat submit reducer and map them to the existing guild-dissolve and friend-delete intents. `/占用内存` can be omitted, but should then not be sent as chat.

**状态：不修（功能缺口（斜杠命令））**


### CHAR-23: PageUp/PageDown in-place turning is contradicted inside the repo. S4
- **Original:** `GameMain.cpp:531-538` (`GpSpc->Rotate(±1)` plus SendSpcDir).
- **Remake:**
  - `client/docs/hotkeys-chat-source-contract.md:33` requires the rotation.
  - `client/src/game_render/input/source_key_tests.rs:73-90` asserts `page_keys_are_not_bound` (added in b76947121).
  - The keys are unbound.
- **Fix:** decide which is right, then align the contract doc or the hotkeys table.

**状态：不修（用户决定不做 PageUp/PageDown 转向）**


### CHAR-24: Ctrl+K follows the checkbox instead of `!IsRunning()`. S4
- **Original:** `ORIG-C GameMain.cpp:407-411`. VCL OnClick fires only on a value change, so Ctrl+K is a no-op during an exchange started from idle, and after one that started from normal mode.
- **Remake:** `client/src/platform/assistant_window/run.rs:11-16` toggles `run_checkbox_checked`.
- **Fix:** set target = `!running`, and do nothing if the checkbox already equals it.
- **状态：已修复（90041dceb）**

### CHAR-25: the 效率保护 counter drifts when there is no 随机传送符. S4
- **Original:** `Assistant.cpp:1945-1951` returns straight away, even when the use fails.
- **Remake:** `server/crates/server/src/assistant/efficiency.rs:39-57` falls through and advances `efficiency_action_ticks`.
- **Fix:** return whenever the position branch fires.
- **状态：已修复（7b714bc6e）**

### CHAR-26: 自动保存助手统计记录 is drawn disabled. S4
- **Original:** `Assistant.dfm:1805-1812` shows a normal checkbox (no code behind it).
- **Remake:** `screen_ui/assistant/statistics/view.rs:68-92` draws it greyed out.
- **状态：已修复（90041dceb）**

### CHAR-27: sale rejections on the assistant item page show as a hover tooltip, not a modal. S4
- **Original:** `Shop.cpp:218-227` uses `ShowMessage` for 「此物品不可出售！」 and 「回城后才能出售！」.
- **Remake:** `client/crates/core/src/assistant/items/update.rs:49-55` sets the text, and `screen_ui/assistant/items/view.rs:170-172` shows it only on hover.
- **Fix:** route it to the message modal.
- **状态：已修复（90041dceb）**

### CHAR-28: the remake adds server rejections and messages the original did not have. S4 (informational)
- **UsePoint:** `session.rs:19646-19683` replies 「没有足够的潜能点 (有 N)」 / 「未知属性」. The original failed silently (`GameMain.cpp:5850-5876`). Its negative-point exploit was an original bug (n/a).
- **Skill upgrade:** `skills.rs:2347-2440` also enforces 需要元神 and 需要技能 on the server. The original checked them only on the client (blade2 `KmSkill.cpp:1522-1551`).
- **Casting:** upgrading while casting is refused (`session.rs:18181`).
- All of this is hardening; no action needed.

**状态：不修（说明性条目）**


### CHAR-29: the 看属性 reply has no 门派 field. S4 (informational)
- **Original:** `SendSeeState` copies `Menpai` (`GameMain.cpp:6297`), but `SeeState.cpp` never displays it.
- **Remake:** `TeamInspection` (`shared/src/models.rs:5271-5300`) has no menpai field.
- No visible difference; no fix needed unless another window starts using the field.

**状态：不修（说明性条目）**

### Original bugs and deliberate deviations (not findings)
- **Original bugs (n/a):**
  - The class 4/5 EXP thresholds overflow DWORD/int (`GameMain.cpp:6731-6760`). The remake uses i64.
  - 免死金牌 is never consumed (`4939-4940`). The remake keeps the quirk on purpose (`death.rs:121-133`).
  - 天眼符 is not consumed.
  - SeeState shows 「仙子/使者」 even with no 花名 (`SeeState.cpp:160-164`). The remake hides it.
- **Not wanted:** the anti-addiction zeroing (`m_Prevent`, `GameMain.cpp:14375-14376, 14400-14401, 6805-6806`). It is a compliance feature.
- **Deliberate:**
  - Assistant settings are stored per character on the server, not in one `\config.ini` per install.
  - 生命显示 defaults to on (user decision; `db.rs:1669`).
  - AutoChat truncates at 79 bytes without splitting a GBK glyph (fix of an original bug).
  - The 武陵源 city quad.
  - The bag gate scaled to 200 slots.

## Could not verify
- **Script-driven costs:** the 飞升 and 洗点 requirements and costs live in the task scripts run through task_ir. I spot-checked them only.
- **Buffs:** per-function stacking and durations in `SetSpcStateEffect`, beyond spot checks. The edge cases of the full-rage (dander) +20%.
- **Team refresh:** the member-level refresh on the remote level-up paths (see CHAR-08).
- **Guilds and the ranking view:** guild 称号 (`SetSpcTitle`/`AssignGroupTitle`); the original `top1000` DB view is not in the source tree.
- **Assistant:**
  - That the server accepts the remote 打开仓库/打开商店 from any map.
  - That every gather/dig node has a remake gathering rule. The client copies of `shop\物品\采集.txt/挖矿.txt/剥取.txt`, `config.ini` and `Task\TaskNPC.ini` are not in `xlqy-assets-current/Usr`.
- **Exp label:** the exact original output of `sprintf("%.2f%")` (trailing lone `%`). The remake prints `xx.xx%`.
- **Colours:** small colour differences against the 16-bit `GpRGB` values (labels at (225,215,184) vs the remake's TEXT (229,221,188)). These need a visual check.
- **HUD top:** the top-left HUD (head, life/thew/mana bars) is drawn by other original files (Menu/Head). I did not audit it here.
- **Runtime:** this was code reading only; I ran no tests and no E2E.
