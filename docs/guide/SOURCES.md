# 游戏指南：资料来源与待确认事项

Maintainer notes (not published on the website). Each section lists where the
facts in the matching guide page come from and what still needs checking in game.
When the server code changes, re-check the claims listed here.
"guide.html" below is the old single-page guide of the website (site/pages/guide.html, no longer in the repo).

## newbie.md

Evidence (repo the repo):
- Login/单机版: site/pages/guide.html (existing text) + mobile/godot/scripts/PregameView.gd ("单机版在本机运行，不需要网络；存档只保存在这台手机上") + client/src/runtime_config/play_mode/. Register/login wording kept from guide.html, not re-verified in UI code.
- Profession blurbs: PregameView.gd sect descriptions (释家·武士 / 儒家·法师 / 道家·道士) + docs/gameplay-overview.md §3 门派 (儒法力最高). "道家能治疗" from docs/skill-system-taxonomy.md (道家/符术 治疗、复活).
- Name length: server session.rs source_character_creation_name_error: GBK 2..=16 bytes ("最多8个汉字或16个字母") plus GB2312/ASCII class check. site guide.html says 7 汉字/14 字节 — the client input box may cap at 14 bytes; I did not find the client limit. Uncertain: if the client caps at 14 bytes the practical max is 7 汉字.
- Starting state: 100,000 钱 and the bag (尺素仙笺 + 新手大礼包): starter_pack/contents.rs, starter_pack/mod.rs; skills at rank 1, gathering skills at rank 5: starter_pack/skills.rs; same numbers in client/crates/core/src/activity_hub/guide/basics.rs.
- Four minimap buttons 活动/打宝/工坊/仙坛: client/src/screen_ui/hud/activity_shortcuts/mod.rs draw_v3_four_capsules. The in-game guide (guide/basics.rs, 常用入口) still names the six older buttons.
- "先吃 1 颗经验丹就能穿上": the pack's equipment is the tier-50 set (data/items/equipment_lines.json); its exact wear levels (50–58) were not read again, 60 covers them. The mount needs 60.
- 尺素仙笺: task\物品\尺素仙笺.txt -> talk\主角\仙侣.txt (仙侣使者, free trip to 故事老人, UseItem(0)). 故事老人 talk\杭州城\故事老人.txt: "先去找韩闯", AddTaskLog("序言"). Coordinates from data/monsters/by_map.json with display = (x/128, y/64) (verified vs 新手指导员 text "东施(97,148)").
- 新手指导员 talk\杭州城\新手指导员.txt: ≤10 级 free double exp (RunTask 新手双倍经验), 新手任务 list, 等级任务帮助 -> 系统提示 -> 提示_10级 (free trips via RunTask trap scripts).
- Desktop keys: client/src/game_render/input/hotkeys.rs (WINDOW_KEYS incl. G 藏珍阁 (OpenCashShop), J PlayerLog 江湖日志 — both missing from site guide.html; K / Ctrl+K; H, M, C, Tab, Q, Z, X, Space, -/+; Alt+1..6, Alt+7; digits 1..5; F-keys). Mouse rules and Esc behaviour from guide.html (not re-verified). F10 = 捕捉宠物 from data/skills/default_quick_bar.json.
- Phone: mobile/godot/scripts/OuterHud.gd (joystick "stick", buttons 背包/角色/武学/任务, ≡ 菜单 list, 上坐骑/下坐骑, 挂机/挂中, 回城复活, 拾取, 对话 + 换, PK label 和/切/仇, map pill -> map sheet, minimap colours), SkillWheel.gd (attack + 4 skills + ⇄ + page), WorldStage.gd (tap world, pinch zoom), HudLayoutEditor.gd + OuterHud enter_layout_edit "Called from 系统设置". PK switch on phone: PrimarySheets.gd build_character header buttons char.pk.0/1/2 (和平/切磋/仇杀); HUD label is MOUSE_FILTER_IGNORE (display only). "空技能键打开技能界面" from SkillWheel.gd open_skills_requested.
- Phone item use: PrimarySheets.gd bag.use_btn "✦ 使用物品" (selection flow assumed).
- 仓库管理员 (9696,10992) -> (75,171) next to 欧冶子 (74,171).
- Auto-path current-map only: client/crates/core/src/reduce.rs AutoFindTask/AutoFindNpc, assistant/tasks/update.rs.

## quests-main.md

Coverage: 70 catalogue tasks (ch1 shared 40 incl. 序言/序言二 prologue logs, immortal 15, demon 15). All 70 are covered except
捉万年草精 and 捉娃娃鱼 (【十步一杀】): no NPC dialogue or script ever adds them (only 删除任务\捉娃娃鱼.txt and a GetTaskLog in
病失三魂奖励.txt reference them); dialogue_candidates are empty in main_story_e2e_catalogue.json. Omitted from the guide as unreachable.
序言二 is just a log added by 华陀 together with 千里江陵/曲径通幽 (talk\太湖湖底\华陀.txt:106,147).

Coordinates: display = floor(x/128), floor(y/64) (client/src/screen_ui/hud/minimap/mod.rs:287 comment; matches 序言 text "韩闯[30,143]"
vs raw 3898,9179). NPC positions from data/monsters/by_map.json; scripted spawns from AddPosNpc args in task_ir.

Arc order (differs from catalogue arc list order). Evidence:
- 慧明方丈 talk (task_ir client talk\杭州城\慧明方丈.txt): L<20 return; 灵隐妖僧<4 return; then 风波无定 → 南湘之戒 → wait 黄金玲珑==4 →
  太湖妖怪 → 秋风鸿雁 → 血图天月. So 跃马江湖 before 纵横天下.
- 风月婆婆 (talk\天目山\风月婆婆.txt:2-31): L<25, 魔种初踪!=6 return; 黄金玲珑==0 offer (solo). 风花雪月 branch after that needs 2-person team.
- 释武尊 (talk\杭州城\释武尊.txt:32): 血图天月!=2 return before 十步一杀 → 十步一杀 after 纵横天下.
- 妙善 (talk\天台山\妙善.txt:12-66): 十步一杀==5 → 慈航普渡; ==6 → 十方之墓.
- 月落西陲 vars ($风花雪月/$太公垂钓/$月色五香/$青炔火玉) are not checked by any NPC outside that arc → optional.
- Chapter 2 order: 飞飞仙女 Proc 凡尘仙女 needs 尽释前嫌>=3 and 捕风捉影>=2 (talk\武陵源\飞飞仙女.txt:95-96); 黄雷子 Proc A needs
  尽释前嫌>=4; 兰溪子 A needs 霹雳黄雷>=2; 白坤子 A needs 鹤发顽童>=1 then 其人之道; 黑炎子 A needs 其人之道>=4; 赤风子 A needs 坐地取利>=3,
  虎煞淫威 needs 凡尘仙女>=3; 江陵府韩闯 B needs 虎煞淫威>=2; 往日重现 needs 他乡故知>=3; 神归仙界 needs 往日重现>=5 + 五色仙石之仙.
  Demon: 五损魔君 needs 爱财如命>=8; then 魔途献艺→清理门户→兴风作浪; 兰溪子 B needs 兴风作浪>=7 (花露凝心); 白坤子 B needs 花露凝心>=2;
  黄雷子 B needs 有怨必报>=2; 赤风子 B needs 黄雷入魔>=4; 黑炎子 死债生讨 needs 长舌八卦>=5; 五损魔君 魔海螳螂 needs 花露凝心>=2 and
  死债生讨>=4; then 引蛇出洞 (魔海螳螂>=4) → 同室操戈 (引蛇出洞>=4) → 快意恩仇 (同室操戈>=7) → 一拍两散 (快意恩仇>=6).

Lane choice: GetClassType returns player.asc_path (0 none, 1 仙, 2 魔) — server/crates/server/src/task_ir.rs "GetClassType" handler;
AscPath enum shared/src/models.rs. Path chosen with 一次飞升丹 at 60 白名 (docs/gameplay-overview.md §3). 华陀.txt line 19 `If(ct==2)`
(sic) is replayed by task_ir/source_if.rs so demons reach Proc B (test main_story_chapter_two_demon_entry_follows_huatuo_proc_b).
UNCERTAIN: 华陀 Proc A/B do not check chapter-1 completion (only $千里江陵==0 / $曲径通幽); guide just says "选好仙或魔以后去找华陀".
Server tests seed CHAPTER_ONE_DONE vars, so finishing ch1 first is the intended path but not enforced by script as far as I can see.

Rewards: all from AddExp/GiveGold/AddNumen/AddFame/GiveItem/GiveTaskItem in task_ir server scripts:
弦真之虑.txt:49-61; 灵隐妖僧奖励.txt:34-37,49-80; 魔种初踪奖励.txt:51-95; 血图天月.txt:9-56; 月色五香奖励.txt:30-33;
慈航普渡奖励.txt:21-73; 妙善的奖励2.txt:27-68; 尽释前嫌.txt:38-41; 捕风捉影奖励.txt:11-15; 神归仙界.txt:59-62;
兴风作浪.txt:87-90; 死债生讨的奖励.txt:54-57; 一拍两散.txt:87-90. GiveGold = 钱, the only currency (server/crates/shared/src/v3/currency.rs).
GetProfession mapping 0=释(or 散人),1=儒,2=道 (task_ir.rs source_profession_value); GetSex 0=男 (models.rs Gender).
Exp cap → 元神 at 100,000/1 (shared/src/formulas.rs add_exp; welfare EXP_PER_NUMEN). Once-per-character reward: task_reward_allowed
→ rewards.record_task_reward, message "不能重复领取任务奖励" (task_ir.rs ~4116).
UNCERTAIN: task file reward_text "声望：1" on 仙侣起程 (task_objectives.json) is not granted by any script → not listed.
UNCERTAIN: 月落西陲 — reward script runs for the player who talks to 渔翁; I infer both players must each talk to 杜十娘 then 渔翁
(杜十娘奖励2.txt / 月色五香奖励.txt use own task vars + GetTeamTaskVar of partner). Not tested end to end by me.
UNCERTAIN: GiveTaskItem class/quality args (e.g. 1,4 / 2,4) not interpreted; guide just names the item.

Level gates: GetLevel checks in talk/task scripts: 释武尊/小青/柳*/小和尚/慧清 10; 慧明方丈/马致远/赵开/原界之门 20 (给赵鸣之书.txt
says 10 but 慧明方丈 gate is 20); 风月婆婆/渔翁/太公佑/文清/杜十娘/阴阳书生 25; 元元师太/红叶居士/文丑丑/华陀 Proc C/万年草精 40;
梦影石/往日重现.txt 60. 启缘使者 八仙 36 (talk\杭州城\启缘使者.txt:105-106). Chapter 2 江陵府韩闯 and 樵夫周 also require
GetClassLevel>=1 (飞升 at least once) — implied by lane.

八仙 gate for 慈航普渡: talk\天台山\妙善.txt:18 `If($八仙元神>=2)`; $八仙元神 set to 2 only by task\杭州城\启缘使者的奖励.txt:77.
Confirmed by server test session/main_story_driver_tests.rs:501-511 (AFTER_THREE_BRANCHES_VARS includes 八仙元神=2). Not listed as a
prerequisite in main_story_e2e_catalogue.json — reviewer may want to double check.

洗心先贤 checks exactly 11 启缘篇 logs (洗心先贤奖励.txt:15-69) although its text says 十二件好事.

Gathering gates: server session.rs ~5946-5957: node gather needs player.level >= required_level*10 and skill level >= required_level;
item-interaction (peel) only the skill level. Tiers from data/gathering/catalogue.json (断龙石 三~五级矿藏; 洛羽仙芝 三~五级药草;
五倍子 三级; 天麻/防风 四级; 薄荷 五级; 乌蔹莓/芍药 六级; 金沙矿石/翡翠 六级矿藏; 葛根 初级药草) and peeling.json (雪貂 3; 熊/鳄 7).
清凉花露 recipe from data/items/crafting.json (薄荷5 晨露水3 乌蔹莓2); 香皂 = 香樟树叶10 + 香料8. 清酒/黄酒/二锅头 8 each in shop
normal/杭州城/客栈 (data/items/shops.json); I found no other shop selling them.
Task drops need the task accepted and not finished: server loot.rs ~182-184.

Mechanics quirks (server reproduces source behaviour; I describe the effective flow):
- 人厨子: if 剥取 skill >=3 the accept branch has GetSelection without Select (talk\雁荡山\人厨子.txt:27-28) — may not accept for players
  with 剥取 3+; UNCERTAIN how server handles. Low-skill branch works.
- 风月婆婆/杜十娘 opposite-sex check prints "你的男伴呢" but does not Return; 文清/太公佑 do Return → effectively needs 男+女.
- 黑炎子 爱财如命 step 6 checks 东门 twice and never 北门 (talk\江陵府\黑炎子.txt:206-220); guide tells players to post all four anyway.
- 爱财如命一.txt `SetTaskVar($爱财如命==7)` is parsed as value 7 (task_ir.rs ~10162 comment).
- 赤风子 and 胡八卦 stand together at 江陵府 (212,194) and their talk scripts list the same tasks; guide names only 赤风子.
- 一拍两散 choice branch: talk\巫山秘道\赤魔侯.txt:37-46 (选项1 → 一拍两散.txt 象魔獠牙/锤象魔; 选项2 → 一拍两散一.txt 熊怪之皮/巨熊怪).
- 千里江陵.txt / 曲径通幽.txt take 封印的元神 if carried.
- Task window reset button: client/src/screen_ui/tasks/view.rs:389; reset scripts under task\删除任务\ (e.g. 元元师太 reset clears the
  whole 十步一杀 arc).
- 任务查询 (Y) lists TaskNPC.ini slots (client/src/screen_ui/tasks/query.rs:1); no main-story task appears in task_presentation.json
  offer_npcs → claim "主线不在任务查询列表里、一般没有叹号" (npc-task-marks.md: 叹号 only from TaskNPC.ini).
- "主线不能挂机": docs/changelog.md:444.
- Monster locations without fixed spawns (护宝小妖, 魔界守门犬, 九尾狐, 雷兽, 寒冰尸魔, 无头魔 etc.) are script-spawned near the quest
  NPC; 游客 (太湖) position is randomized (RandomNpcPos) so no coordinate given. 魔盗 approx location from by_map (武夷山 ~96,290).
- 神归仙界 kill targets: populations.json lists them in 衡山山洞.

## quests-baxian.md

Scope / counts
- 八仙: 20 task definitions covered (1 parent 【八仙】八仙元神 + 19 sub-tasks: 手足情深, 寻找蓝迦, 罪魁木魈, 寻找钟兴, 断水流, 杀死猪精, 拜访无师通, 无师自通, 白牡丹, 洞宾指剑, 古岩精, 少林叛僧, 贪婪的叛僧, 尚书大人, 缉捕凶徒, 帮助赵大妈, 回复尚书, 金仆一, 采和归元).
- 飞升: 9 飞升任务 definitions (话说仙魔, 渡仙之法, 渡魔之法, 羽化飞升, 百炼真魔, 天人五衰, 魔运五转, 殊途同归之飞仙, 殊途同归之飞魔) + 2 五飞 scripts without definitions (仙道降龙, 鬼海魔劫) + 4 飞升丹.
- 新手: 13 新手任务 definitions (【启缘篇】 parent + 12 quests). All 12 listed.

Source choice (important)
- Quest texts: data/tasks/task_ir.json task_definitions (original Task/*.txt INI) + client talk scripts + server Task scripts. (The old folder data/quests put the steps of one quest under the name of another and is gone.) The parent 【八仙】八仙元神 is just the umbrella log; it completes (log=1) in task\杭州城\启缘使者的奖励.txt.
- "完成" in definitions = number of log steps, not a repeat limit. Every sub-script guards with GetTaskLog so each runs once.

Key evidence (task_ir ids)
- Weekly ring, odds, trade (3.0, not in the source): server/crates/server/src/quest_ring.rs, task_ir/eight_immortals.rs, data/operations/quest_ring.json.
- Start + level 36 gate + final reward: talk\杭州城\启缘使者.txt Proc A (If $l << 36; SetTaskVar 八仙元神=1; AddTaskLog 【八仙】八仙元神); task\杭州城\启缘使者的奖励.txt (GiveGold 3000, AddExp 233400, AddFame 10, GiveTaskItem 启缘之戒 if GetSex==0 / 缘启之戒 if 1; Gender Male=0 in shared/src/models.rs; SendMsgToWorld).
- Chain links: talk\杭州城\莫再提.txt (手足情深 0..7, gives 信物 via task\杭州城\寻找蓝迦.txt); talk\武夷山\蓝迦.txt (only 武夷山 蓝迦 is placed; gives 铁拐李 via task\杭州城\蓝迦的奖励.txt, then AddTaskLog 寻找钟兴/杀死猪精/拜访无师通); talk\杭州城\钟兴.txt (NpcAttack, kill var 钟兴==1); talk\杭州城\断水流.txt + task\杭州城\断水流的奖励.txt; task\物品\被禁锢的元神.txt (needs 黑曜石, gives 韩湘子元神); talk\天目山\无师通.txt + task\杭州城\无师通的奖励.txt (AddTaskLog 白牡丹/古岩精/少林叛僧/尚书大人/金仆一); talk\杭州城\{白牡丹,李长生,刑部尚书,赵大妈,少林叛僧,金仆一,无名道士}.txt; talk\奇石洞\古岩精的宝箱.txt + task\杭州城\古岩精的宝箱.txt; task\杭州城\再找尚书.txt (曹国舅).
- Sub-quests give no exp/gold: none of the listed 八仙 task scripts call AddExp/GiveGold except 启缘使者的奖励.
- Lost 元神 re-issue: task\杭州城\补*元神.txt, called from each giver NPC only when the player lacks the item; they check the sub-task log (e.g. 补何仙姑 needs 贪婪的叛僧 log >= 1). 补铁拐李/补韩湘子 also read GetTaskLog($八仙元神) — a log name without the 【八仙】 prefix, probably always 0, so no extra limit. Not tested.
- Drops: data/monsters/source_drops.json task_sections (古岩精 炙热的金钥匙 1/2; 猪精 被禁锢的元神 1/1; 木魈 木魈头颅 1/2; 四凶徒 heads 1/1; 山妖 云锦/杜木/秦墨/红烛 1/3; 石藤怪 火剑 1/4, 上等紫檀木 1/2; 岩魔 千年人参 1/2; 火岩精 千年雪莲 1/2; 独角仙 龙蜒草 1/3; 驯鹿 鹿肉精华 1/2). Server rule loot.rs ~L231: task drop only when task_<name> var exists and progress < completion => "must accept first". Percentages in the guide are written as "约 1/N"; each roll is per kill with a per-kill drop cap (source_drop_cap), so real rates may be a bit lower.
- Shops (items/shops.json): 玉莲钗 头饰店老板 128, 铁仙护腕 护腕商人 176 (杭州城). A boss drops one row of its table and the row goes to the end (`loot.rs`), so 1/1 of 13 such rows is every 13th kill.
- Normal drops (drop_sections): 玉莲钗 青翼蝠王 1/1, 吸血蝠王 1/2 (七星洞); 铁仙护腕 火蟾精 1/1, 诅咒火蟾精 1/2 (太湖); 黑曜石 冰之守护 1/2 (七星洞二层), 小麻包 1/1 (小麻包 has no placement, omitted); 女儿红 盗贼 1/3..1/6, 雪貂 1/3 (仙霞岭秘道). Quest text says 玉莲钗/铁仙护腕 come from 仙霞岭密道/奇石洞 — data disagrees; I followed data. Monster maps from monsters/population_by_map.json.
- Shops (items/shops.json): 天蚕丝 丝线 (杭州城/江陵府 丝线商人); 鸡蛋, 灵符 杂货 (杂货铺掌柜 杭州城/江陵府); 鸡蛋 also 肉铺/粮店. Gathering (gathering/catalogue.json): 天青石 = 3级矿藏, 灵芝 = 3级药草 entry, 雄黄 = 四级灵石. 黑曜石 from 小二: task\杭州城\小二的奖励.txt (level >= 41, 8 水草粉, also exp 13000) via talk\杭州城\小二.txt L46 — start conditions of that quest not checked.
- Coordinates: client shows world x/128, y/64 (client/src/screen_ui/hud/location/projection.rs, minimap/mod.rs cursor_coordinate_label, core npc_search/projection.rs). Computed from data/monsters/by_map.json x,y. Cross-check: 新手指导员 script hard-codes 东施(97,148), 程仁(65,191), 李普(100,186), 李氏(104,214) — matches (李氏 computes 104,215; I used the script's 214).
- Ring: equipment_lines.json lists 启缘之戒 tier 30 (task text says "38级戒指"); I did not state a level. Starter pack ring = 启缘银戒/缘启银戒 (starter_pack/contents.rs profession_set), so 八仙 ring is lower tier. Ring upgrade costs at 启缘使者 Proc B (元神 = GetNumen currency, not the 八仙元神 items).
- Repeat after 一飞/二飞: 一次飞升丹/二次飞升丹/渡仙/渡魔/羽化/百炼 scripts call ClearTaskLog => task_state::clear_source_task_data wipes task_log, records, vars. So the 八仙 chain should be startable again. Not tested in game. 三次飞升丹 does not ClearTaskLog; 4th/5th ClassUpgrade clears vars only (ascension.rs -> clear_source_ascension_sections). After 四飞 the 启缘使者 var resets but the log stays, so a second run would probably end at "该任务已经完成" or fail on AddTaskLog of a terminal record — uncertain, so the guide says only once except 一飞/二飞.
- Delete/abandon: task_presentation.json reset_capabilities include task\删除任务\【八仙】八仙元神.txt, which refuses once the parent log != 0 ("此任务已经完成"). How the UI exposes reset (任务栏 button wording) not verified.

飞升 evidence
- ascension.rs: requirement 60 + 10*class (60/70/80/90/100), class 1-3 => level 1 exp 0; 4th => level 90, 5th => level 120, clears task vars. Stage caps shared/src/formulas.rs SOURCE_TOP_LEVELS [60,70,80,90,120,150].
- Pills: task\特殊道具\一次飞升丹.txt (level>=60, class 0, choose 仙/魔 via talk\主角\一次飞升丹.txt, ClearTaskLog, gives 二次飞升丹), task\物品\二次飞升丹.txt (70, class 1, ClearTaskLog, gives 三次), 三次 (80, class 2, AddExp 96938888, gives 四次; no ClearTaskLog), 四次 (90, class 3, gives 强化宝石 100). 经验丹 grants removed at load (task_ir/ascension_exp_pills.rs); 飞升礼包/三次/四次飞升礼包 GiveItem suppressed (task_ir.rs REMOVED_ASCENSION_PACKS ~L892, ~L8644). Skills auto rank 1 (task_ir.rs ClassUpgrade host ~L4945, starter_pack::skills::grant_stage).
- Starter pack: 1x 一次飞升丹 + 3 经验丹 (starter_pack/open.rs, contents.rs ASCENSION_PILL/EXP_PILLS).
- Shop: 藏珍阁 sells no 飞升丹 (not on the shelf in data/v3/economy.json utility_shop).
- Quest NPC placements (monsters/by_map.json is what world.rs loads): placed = 诸葛一世 武夷山, 大愚先生 天目山, 血魔 武夷山秘道, 毒瘟魔蛟/魔尊/柳青武/厉妄魔君 洞庭湖; NOT placed anywhere (by_map, population_by_map, quest_target_spawns) = 许真君, 太上道君, 金黎天君, 神君, 柳青书, 仙将, 魔刀将, 魔教妇人, 天兵统帅, 魔界统领, 魍, 魅, 魑, 炎龙, 魔蛟. So: 一飞 both paths and 二飞(魔 百炼真魔) look doable; 二飞仙, 三飞 both (魔运五转 needs 魅/魍), 四飞 both (need 神君 etc.), 五飞 both (炎龙/魔蛟 missing; 仙 also 金黎天君) look NOT doable by data. docs say "五飞走飞升任务" — contradiction; needs a dev check before publishing. The guide states it softly ("可能暂时做不了").
- 五飞 details: task\飞升\仙道降龙.txt / 鬼海魔劫.txt (class 4, level 120, 声望 >= 500, items, kill 炎龙/魔蛟, ClassUpgrade, AddExp 10000000). The NPC map for 金黎天君 = 武当山 is from talk\武当山\金黎天君.txt path only.
- 一飞 quest: talk\武夷山\诸葛一世.txt, talk\天目山\大愚先生.txt (menu option 1 "我的修为达到了瓶颈"), talk\武夷山秘道\血魔.txt, task\飞升\渡仙之法奖励.txt / 渡魔之法奖励.txt (900 s limit, 30+30 kills, ClearTaskLog). 灭寂果/血灵食 are gathering items (gathering/catalogue.json); exact gather node level not checked.
- 百炼真魔 幽冥邪魄: task drops 断狱无常 鬼魄元魂, 血腥冥鬼 妖魄元魂, 炼狱魔神 魔魄元魂 (all 1/1, placed in 桐柏山秘道二层 ~ (96-101,139-147)); the combining recipe was not verified.

新手 evidence
- talk\杭州城\{东施,程仁,严老汉,丫鬟月娥,李普,冯老伯,薛公子,翠兰,李氏,齐夫人,谢老汉}.txt and task\杭州城\{东施借镜,手足情深,消灭害虫,送桂花糕,情定终生,红蚂蚁粉,行侠仗义,搜集羊毛,救死扶伤,失而复得,清除隐患,毛衣传情}.txt (exp/gold/fame/items read from AddExp/GiveGold/AddFame/GiveItem/GiveTaskItem). Recommended levels from talk\杭州城\新手指导员.txt NewBieTasks menu. No level gate in these scripts.
- Equipment item kinds inferred from item names (金鳞刀 etc. = weapon, 古铜甲 = clothes, 迎风头盔 = head, 暗光护腕 = bracer, 急速靴 = boots, 运和三才/藤花项链 = necklace). 救死扶伤 ring: GiveTaskItem("乌金戒指",0,2,0) — quantity is not an argument of GiveTaskItem (args are class/quality/appearance), so 1 ring.
- 送桂花糕 reward (task\杭州城\送桂花糕.txt L17-24): profession value 0 gets 馒头 4; others 馒头 1 + 清酒 3. Profession value mapping (释/儒/道) not resolved.
- Double exp: task\活动\新手双倍经验.txt SetFlagTime(0,3600) for level <= 10; assumed flag 0 = double exp.
- Drops: source_drops task_sections (红蚂蚁 红蚂蚁粉 1/1, 野山羊 山羊毛 1/1, 螳螂 螳螂卵 1/1, 赤血蝶 蝴蝶粉末 1/1, 食人草/毒刺兰/食人花/血祭葵 包袱 1/5, 兽王 尖牙 1/1).
- 新手指导员 placements: 杭州城 (76,175), (64,120), (141,96), (135,180).

Not verified / open doubts
- No in-game playtest of any step; flow derived from scripts only.
- Whether 古岩精/猪精/木魈/凶徒/钟兴 respawn quickly after another player kills them.
- 黑曜石 from 小二 quest start conditions; 小麻包 placement.
- Gemini proxy not used.

## quests-loop-daily.md

(for editors; not player text)

Coverage
- 循环任务: 25/25 (钟步庭 13, 钟步修 12) + 特殊奖励.
- 等级任务: 172 in data; 169 tabled; 3 listed as unreachable (仙侣奇缘, 翻天印, 药店伙计).
- 特殊任务 in scope (57 total minus 20 【八仙】 files = 37): all 37 mentioned (rotation 5, weekend 3, other daily 6,
  八卦秘阵 chain 4 incl. 收集水晶, 千里神舟 1, unreachable/uncertain 18).
- 触发任务 4/4, 商旅任务 3/3, 结婚任务 3/3, 【结缘篇】 16 quests in 5 chains (佳偶天成 6 by task_type incl. 斩除花妖
  which is actually a 旅行任务 orphan), 【惜缘篇】旅行任务 10 (璇玑图 4, 智者侠义 3, 贞光明珠 2, 斩除花妖) all orphaned,
  【鬼海魔劫】/【仙道降龙】 1+1. 情侣任务 比翼双飞/夕阳无限 (task_type 情侣任务) NOT tabled: their only starters
  (task\杭州城\比翼双飞任务1.txt, 杨大爷的任务.txt) have no callers and the catalogue maps 比翼双飞 into main arc 【月落西陲】;
  left to the main-story writer.

Method / evidence
- Quest list, step text, shown rewards: data/tasks/task_presentation.json `tasks[]` (from the source task .txt files).
- Starters + level gates: data/tasks/task_ir.json server_scripts+client_scripts; every AddTaskLog/AddTeamLog site,
  walked back through If/EndIf guard blocks (If(...)…Return) and enclosing Ifs. "<<" = "<". Level = `If($L << N) Return`.
  Cross-checked against TaskNPC (`task_presentation.offer_npcs[].rows[].query_level`): all agree except 为民除鳄
  (script 56, TaskNPC 58 -> used 56). Odd syntax `AddTaskLog($"寻找皇宇飞")` in talk\武陵源\武梦回.txt fixed by hand.
- NPC map = talk\<map>\<npc>.txt AND NPC fixed placement in data/monsters/by_map.json (the server's fixed_npcs source).
  Unplaced starter NPCs: 金黎天君 (仙道降龙), 莫道长 (试炼诀任务 step 2), 柳老头 (寒食祭祖), 二妮/玉环 (spawned by item
  scripts 固魂符/古玉环 RunScript, OK), 孙道士@杭州城 (翻天印).
- Rewards: shown reward_text compared with AddExp/GiveGold in reward/completion scripts (scripts that SetTaskLog/DeleTaskLog the
  quest). ~150 matched exactly. Corrected from scripts: 千金换蟹 (script gives 500 钱 + ring, text says 1000),
  丧女之痛 (items ×20, text says ×3), 云上仙人/厉鬼冤怨/血衣迷踪 (text "若干/一定"), 武师的烦恼 (choice, 武雄.txt),
  鳞片的奥秘 (paid with 消灭毒蛇, 施老头的奖励.txt). Rest = shown text. Item counts compared automatically; only 丧女之痛 differed.
- Loop quests: talk\杭州城\钟步庭.txt, talk\杭州城\工作二.txt (menu thresholds l>=5,9,…,49; kill checks in Proc ftask),
  talk\江陵府\钟步修.txt (GetLevel <50 refuse), talk\江陵府\工作二.txt, task\特殊任务\循环\*奖励.txt (exp by GetClassLevel:
  cl<2 / ==2 / ==3 / ==4; no branch for 5 -> 五飞 gets gold only), 循环控制.txt/循控江陵.txt (Day/循环活动 >=10 stop),
  特殊奖励.txt (needs ==10, sets 11, 1/1000 70级仙器碎片, which the script host pays as 强化宝石: task_ir.rs). Daily reset: task_state.rs reset_daily_values (clears "Day" section,
  server-local day, session minute tick). 活跃度 5×10: rewards/mod.rs CYCLE_POINTS/CYCLE_MAX/reconcile_cycle.
  消灭盗贼 ftask checks 金锤盗贼 twice and never 金匙盗贼 (source bug kept). 古迹驱鬼奖励 tests misspelled $古迹趋鬼 (always 0,
  harmless). Random materials: Random(N) with 1-in-several-thousand rolls; described only as "很小的机会".
- Daily systems verified in code: rewards/ambassador.rs (menu rows, daily text "钟步庭、钟步修"), rewards/tables.rs (chests,
  sign-in), rewards/mod.rs (points, caps), rewards/schedule.rs (calendar rows), data/operations/event_calendar.json
  (always_open caves, 元旦 kill_numen 150% and 周末双倍 disabled), afk/activity.rs (daily tasks start at progress 0;
  weekly counts existing week points), data/afk/activity_tasks.json, data/afk/daily_commissions.json, afk/declaration.rs
  (tier by ascension+level), data/goals/weekly_season.json (weekly chests include random_inlay_gem — docs omit this; data wins),
  data/goals/achievements.json (17 rows; 洗练传说 cannot be reached in 3.0, so the guide leaves it out), data/dungeons/tower.json, data/dungeons/trials.json + pet_mount/declaration.rs grade_for
  (御风台 <= threshold seconds; 灵兽谷 has floors and no grade).
- 3.0 daily numbers: chests and sign-in rewards/tables.rs; activity goals data/afk/activity_tasks.json; daily tasks and
  收购 data/afk/daily_commissions.json; weekly chests and season data/goals/weekly_season.json.
- 通天塔 pays from two places: data/dungeons/tower.json by mail (first clear, weekly chest) and data/v3/dungeons_dailies.json
  (server/crates/server/src/v3_service/tower.rs) straight to the character on the first clear of the week; the weekly
  ranking (places 1–50) goes by mail.
- Opening fees 4万/4万/5万 and the 秘境卷轴 fares: data/v3/economy.json secret_realm_scroll.
- 活动中心 pages: client/crates/core/src/activity_hub/mod.rs ActivityTab; 每日日常 pages: client/crates/core/src/daily_panel/mod.rs.
- Highest equipment level per map: data/v3/map_policy.json drop_level_groups, server/crates/server/src/v3_service/gear/drop_levels.rs
  (levels per place: the /main lines of data/equipment_lines.json, tier 40).
- Where AFK works: data/v3/map_policy.json, v3_rules.rs; no offline AFK: data/v3/economy.json enable_offline_afk false.
- 仙侣结: talk\杭州城\仙侣使者.txt sells 1/10/20 for 2万/20万/40万 钱 (task\活动\购买1个仙侣结.txt).
- Rotation rings: task\活动\兑换牛眼泪/兑换许可/兑换杨柳叶.txt, 孝感动天奖励.txt, 幽冥界再袭.txt: DayOfWeek (server: 1=Mon,
  task_ir.rs "DayOfWeek" number_from_monday) + shared Day/循环 <1 => free once per day; else 仙侣结 18/24.
  幽冥界再袭.txt `If($Cl != 3)` refuses everyone not exactly 三飞 (unless progress >= 51). Final rewards from the
  non-CheckDate GetClassLevel blocks (狼来了.txt lines ~739-773, 百草堂奖励.txt, 千年之恋奖励.txt). 循环任务令牌 (held,
  not consumed) / 循环任务符纸 (consumed) -> Proc A (1.5x); 符纸 is not on sale (not on the shelf in data/v3/economy.json utility_shop); 妖祸人间 gives it with a small chance. Where 令牌/
  循环任务宝盒 come from was not traced.
- Weekend/daily events: 观音托梦.txt (week>6, 9-16, Day max 3, starts at 贾富商), 灵鼠藏珍奖励.txt (week>6, 10-18, max 2),
  团聚中秋奖励.txt (week 6/7, 9-11), 混沌五行奖励.txt (cl<4 refused, max 2), 霍捕头奖励.txt (accept needs Day<1 => 1/day),
  恶灵经验/元神奖励.txt (30000 exp / 300 numen), 杀虫王奖励.txt (0-12 杀虫王, 12-24 帮助元宵商), 绿化杭州城.txt (L>=30, AM 1/day).
  Exp ranges quoted as "约" = min/max of AddExp/AddNumen in those scripts.
- 商旅: talk\杭州城\发货商人.txt + task\商旅任务\商旅*奖励.txt (Proc A1..A6 prices; L<20 only A1/A2); Count==10 -> 500.
- 触发 item sources: data/monsters/source_drops.json 骷髅将军 -> 固魂符 (denominator 12), 龙女 -> 古玉环 (12);
  populations.json puts 骷髅将军 in 武夷山秘道, 龙女 in 太湖湖底. Whether loot.rs applies these exact rows not re-checked.
- Timed-event table: rewards/schedule.rs EVENTS; extra details (攻城 phases, 詹天师 for 地宫, double-exp windows) from
  docs/gameplay-overview.md §4.10 (not re-derived from world/source_activity_minute).

Uncertain / not verified
- Whether every original holiday/ring script runs end-to-end in the remake (all are source-vm-parseable with 0 reachable
  unsupported ops, but not play-tested here). 重阳登高 quiz flow; 寒食祭祖 (柳老头 unplaced); 试炼诀任务 (莫道长 unplaced).
- Prerequisite wording "需先做「X」" is derived from task-variable guards (X >= n / X > n / X == n); it can mean "X accepted"
  or "X finished" depending on the quest. Not resolved per quest.
- 钟步庭/钟步修 each check only their own quests, so holding one from each at the same time may be possible; not stated.
- 商旅 Count reset after 10 sales not traced (CountTaskVar semantics).
- Level-quest rewards for chains marked "完成X得最终奖励" not re-derived; shown text kept.
- 跑环 ring step counts ("几十步") from task_presentation completion_steps (41/59/56/80/40), which include branch variants.
- Map coordinates in quest text were stripped (raw x/y unverified as player-visible).

## classes-skills.md

Counts
- Player-learnable professions (server skills.rs is_player_learnable_template): 释家/道家/儒家/生活 only.
  3 professions x 3 schools x 17 skills = 153 combat skills (51 per profession); 13 生活 skills
  (12 func 20 LIVE + 捕捉 func 19). data/skills/新增 (65), 效果 (74), 怪物 (29) are NOT player-learnable.
- Per school: 16 skills max_level 10 + 1 skill (#015, the "62级" tier) max_level 7.
  玄冰凝气 file has 15 level rows but max_level 10; tables trimmed to max_level.
- Paid ranks to max a whole profession: per school 16*9 + 6 = 150; x3 = 450 (rank 1 free).

Creation / classes
- server db.rs build_source_character: profession 0 释家(力30 敏20 体30 精10), 1 儒家(10/10/10/30), 2 道家(10/15/20/20); gender 0 男 /1 女. fight_pts=1, live_pts=1 at creation.
- Weapons by profession from starter pack table (docs/new-character-starter-pack.md): 释 刀, 儒 杖, 道 剑.
- 仙/魔 is chosen at 一飞 (docs/new-character-starter-pack.md "一次（≥60 级白名，选仙/魔）"); docs say ascension opens no new skill tree. I did not find skill differences by 仙/魔 in skills.rs (not exhaustively checked).
- Primary damage channel: combat.rs source_skill_primary / line ~1225: 释家 Physical, 儒/道 Magical.

Learn / upgrade (server/crates/server/src/skills.rs)
- starter_pack/skills.rs grant_all: every profession + 生活 skill at rank 1, free (no fight_pts). Re-granted at each 飞升 (grant_stage).
- upgrade_skill (skills.rs ~2404): from rank k>0 uses levels[k-1].{req_level, fight_point_cost(=school-total prerequisite, NOT a cost), req_numen, req_skill}; spends exactly 1 fight_pts. No gold. req_numen is 0 for every player skill row (checked all files) so no 元神 cost although starter_pack/skills.rs doc comment mentions 元神.
- Because rank 1 is free, the `unlock` gate (e.g. 92级 skills: unlock req_skill 怒雪狂暴5级 etc., unlock req 60/80/90 school points) is never evaluated in the remake; later rows have empty req_skill. So the "前置技能" of the 92-tier skills does not apply. Table columns "升到2级需" = levels[0], "升满需" = levels[max-2].
- School total (source_school_total) sums levels of learned skills with same `kind` (1..3 within profession), including the free rank 1 -> starts at 17 per school. Thresholds <=17 omitted in tables.
- Upgrade is a direct client command (session.rs ~20630 SkillCommandKind::Upgrade), no NPC proximity check. Client guide text (client/crates/core/src/activity_hub/guide/basics.rs:89) matches: 1 战斗点, 不收钱.
- fight_pts: +1 per level (shared/src/formulas.rs add_exp ~198). 一/二/三飞 scripts run ResetFightPoint(0): fight_pts = level + asc*5, skills reset to rank 1 (task_ir.rs source_reset_fight_points, FREE_SKILL_RANK). 四/五飞: +5 fight_pts, level set 90/120, no reset (ascension.rs ~84). My stage totals (60/75/90/105/140/175) are derived arithmetic, assuming 三飞 starts at 60 via 三次飞升丹 AddExp and no other fight-point sources (tasks may grant more; not checked).
- Washing: talk 杭州城 *传功长老 (data/dialogues/maps/杭州城/); Task/洗点/技能/全部.txt takes 启世轮回卷轴; the per-school books (三藏洗髓经, 尚儒徙心经, 真武返世经) have no source in 3.0, so the guide does not mention them. 藏珍阁 prices (data/v3/economy.json utility_shop): 启世轮回卷轴 and 技能洗点卷轴 50万 钱 each. 10级洗点.txt free if level<=10; 20级洗点.txt costs 1000 钱 if level<=20 -- I could not confirm which NPC option runs the 20-level one, so omitted. 物品/技能洗点卷轴.txt = ResetFightPoint(0), UseItem(0): resets every school on use.

Class change
- 万八卦: talk\杭州城\万八卦.txt -> task\活动\转职{释家,儒家,道家}.txt (20万 钱); 转职丹: task\特殊道具\转职丹.txt, 200万 钱 in data/v3/economy.json utility_shop. His own texts are older than the remake (skills "未学习"); task_ir.rs SetProfession wins: skills of the new class at rank 1, life skills kept, quick bar emptied, fight and primary points reset.
- Equipment never changes its class: task_ir/gear_class.rs.

Effects interpretation (verify if precise numbers matter)
- 儒家 attacks have percent=1: damage uses base_magic*(100+magic)/100 (shared/src/formulas.rs resolve_damage_with_roll ~592); elemental values are flat adds. 释/道 percent=0 -> flat add to phys/magic attack. Final damage then scaled by level ratio and defence.
- Cooldown/duration units = seconds (effects.rs tick: cooldown_ticks -= seconds).
- 心法 (冥思, 善慧法届): BASIC costs.{mana,life} are per-second sitting recovery bonus (effects.rs heart_method_sitting_bonus).
- REBOUND: attack.phys/magic = reflect percent; stat_bonus.bonus_life/mana = restore per physical hit taken (effects.rs ~815, apply_on_hit_reaction).
- RECOVER with duration: per-second recovery for `duration` seconds (effects.rs ~805 + tick).
- 怒气 max = life max (formulas.rs ~337, effects.rs 467); gained from damage taken (effects.rs apply_damage_to_player_with_maxima); full rage +10% attack (formulas.rs attacker_rage).
- 会心 passives (梵圣真意, 大衍天雷, 圣地诀): the source GetSpcState (GameMain.cpp:5314) assigns `m_Effect[EFFECT_SUPER]` for every BASIC/active skill, so a later skill without 会心 reset them to 0. The remake sums 会心 instead (effects.rs effective_player_stats); each passive gives +1..+10 by level regardless of the other skills learned.
- 菩提一气 (passive 命中率): the source loads 命中率 but never reads it for a BASIC skill. The remake adds a passive's 命中率/闪避率 to 命中/闪避, matching how the active ENHANCE rows (破甲符, 佛法正身) already count; +1..+10 by level.
- 圣地诀 level 10: the source `[10]` section has a blank `会心=`, so 10级 gave nothing. data restores 会心=10 (linear like [1]..[9] and the other 会心 passives); recorded as a known deviation in tools/parity_audit/skills.py.
- LOWER (咒术) debuff durations on NPCs use (duration/10+1)*10 ticks (effects.rs apply_npc_lower_values) -> roughly data seconds; I omitted durations for 咒术 debuffs. 落魄咒 lowers only physical attack on NPCs (no magical case for NPCs).
- 惊天龙鸣/冰河寒冬 are func 6 with target SELF_OR_CASTER_AREA and damage_cap 0 -> effects.rs ~873 also applies self lower values; area fixup on enemies assumed from description. Not verified end-to-end.
- 明合正气/般若梵兴 negative speed/fixup "shorten" semantics; values shown raw (3→12).
- Summon stats (咒术) not listed in detail; see levels[].attack/defend/stat_bonus, summon index.
- Cast-item: 符术 rows req_item 符纸/桃木纸/画魂纸 consumed per cast (session.rs ~17081/17113). Shops normal/杭州城/符纸 & normal/江陵府/符纸 (符纸道人): 符卷 5, 桃木符卷 10, 画魂符卷 20 (currency "gold" = 钱); Task/物品/*符卷.txt GiveItem 100.

生活
- crafting.rs: add_live_exp cap 50*(L+1)^2; gathering.rs add_source_live_exp 100*(L+1)^2; upgrade requirement skills.rs source_life_required_exp (19 捕捉: 50*L^2; 剥取/摘取/采矿 100*(L+1)^2; else 50*(L+1)^2). Each upgrade costs 1 live_pts, resets exp to 0.
- Exp gain only if skill_level - item_level < 2 (crafting.rs ~1524/1582, session.rs ~6031); amount: gathering node_level+1; consumables recipe_level+1; equipment (recipe_level+1)*2; catch learned_level+1 if learned - pet_level/10 < 3 (session.rs ~16564). Doubled under 双倍生活经验 flag.
- Gathering gate session.rs ~5952: skill level >= node level. The character level is not checked (remake decision 2026-12-13).
- Catch always succeeds (session.rs ~16473 user divergence 2026-11-15); gates: pet level <= player level, skill >= pet level/10.
- Recipe level ranges from data/items/crafting.json recipes: equipment & 烹饪 0-7, 酿酒/制药/炼丹 0-10 (炼丹 9 级 七彩仙丹 unavailable item).
- Life reset items 神农习心经 / 创世衍宏卷轴 (Task/洗点/生活/*.txt); not sold in shops.json; source unknown.
- live_pts allowance: skills.rs restore_life_point_allowance STAGE_FLOOR [0,60,70,80,90,100].

Not used: Gemini proxy (all text written by hand from data).

## systems.md

Evidence (repo checkout the repo, server wins over docs):

MONEY: server/crates/shared/src/v3/currency.rs, data/v3/economy.json. World chat fee: world_chat.rs.

FOURTH ASCENSION AND 五行山山洞三 (also the calendar in quests-loop-daily.md)
- The scroll fee comes from `data/v3/economy.json` (wuxing_3f). See `v3_service/wire_state.rs` for visibility and `v3_rules.rs` for the ascension check before payment and the 五行诀 landing point. The regression test is `secret_realm_wuxing_checks_ascension_before_charging_and_lands_in_open_space`.
- The portals in `data/maps/interactions/catalogue.json` connect floors 2 and 4 directly. 混元大仙 on 五行山东 and 五行山西 in `data/monsters/by_map.json` offers 兑换五行诀 (choice 2 in both talks in `data/tasks/scripts.fbs`). See `data/scripts/task/活动/五行诀兑换.xlqy` for the price and `物品/五行诀.xlqy`, `物品/五行卷轴.xlqy` for the class check, consumption and destinations.
- The three-person tooltip conflicts with the script. The solo rule in `server/crates/server/src/task_ir/solo_team_gate.rs` accepts a player without teammates. The test `solo_player_uses_self_team_dungeon_entry_items` checks the map call. Still to verify in game: exchange at both NPCs, use the item, land on floor 3 and start the assistant.
- `data/v3/map_policy.json` allows AFK via the default policy. See `data/monsters/templates.json`, `data/scripts/task/活动/五行白怪死亡脚本.xlqy` and `server/crates/server/src/world/source_activity_minute/daily_events.rs` for levels, timed bonus experience and the boss. Entry has no time check.
- For 魔魄 compare `宝洞/白怪死亡脚本.xlqy` and `宝洞/七星洞白怪死亡脚本.xlqy` under `data/scripts/task/`. The cave windows stay open via `data/operations/event_calendar.json`. See `data/v3/economy.json` (`soul_exchange`), `server/crates/server/src/task_ir/soul_exp.rs` and `session/assistant_exchange/mod.rs` for the fixed award, unlimited daily count and 杭州城 check. Level 90 requires 50,000,000 EXP in `server/crates/shared/src/formulas.rs`.

WORKSHOP
- Tabs: client/src/screen_ui/alchemy_filter/ (装备强化, 宠骑养成, 炼丹制符, 灵气滤鼎, 修理与额度). 欧冶子 click opens the workshop: client/crates/core/src/equipment_workshop/update.rs take_ouyezi_shortcut.
- 欧冶子 position 杭州城 (9579,10951) from data/monsters/by_map.json; display coords = (x/128, y/64), verified against 新手指导员 dialogue "东施(97,148)" (东施 at 12446,9516) and client/src/screen_ui/tasks/npc_link.rs "[X/128,Y/64]".
- Phone: client/crates/godot-client/src/v3_pages/ (workshop.rs has the tabs, farm.rs 打宝指南, altar.rs 仙坛); menu labels in mobile/godot/scripts/OuterHud.gd.

GRADES AND AFFIXES: data/v3/equipment_rules.json (monster_drop_tables, tier_affix_rules, affix_pool, perk_caps), server/crates/shared/src/v3/equipment.rs. No way to raise a grade: equipment_progression/forge.rs, session.rs (炼化) and the exchange scripts in task_ir.rs all refuse.

ENHANCE
- crafting.rs enhance_source_equipment; data/items/crafting.json equipment_enhancement: class_limits {1:3,2:5,3:7,4:20} but SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP=16 so 神器 max 16 (table rows 16–19 unreachable). Cost = factor × item_level × item_class (enhancement_attempt_cost); numen factor = gold factor/10. Pet item_level = faith-adjusted pet level (pets::source_item_level).
- luck charm +10, star guard (强化保护) used before 强化灵符, both only when failure_regress>0. Pity: enhance_pity.rs THRESHOLD=200, adds success_percent.max(1) per failure (base rate, not including luck charm).
- 强化宝石 is not sold (data/v3/economy.json utility_shop delisted_items); 声望 exchange and 强化灵符 for 10 七宝神仙图 at 仙侣使者 (talk\杭州城\仙侣使者.txt). Charm sources: rewards/tables.rs, data/goals/weekly_season.json, data/dungeons/tower.json, data/v3/equipment_rules.json central_rare_drops. ×1.15 per star: server/crates/server/src/equipment.rs.
- "强化不提高穿戴等级" from docs/new-character-starter-pack.md (2026-12-07 decision) + equipment.rs equip_level_requirement (no star term).

UPGRADE: equipment_lines/plan.rs, data/items/equipment_lines.json costs (tier 0..80 -> 1,1,2,3,4,4,5,10,15); gap_charge refinement+enhancement price difference. Stops at 90 band (no cost row for tier 90).

INLAY: data/items/equipment_inlay.json, equipment_progression/inlay.rs (equipment or mount, kind<8; next_cost = base*2^n; no gold). Random gem sources from docs/equipment-progression-v2.md §4 + rewards/tables.rs RANDOM_INLAY_GEM rows.
- The original two-gem life-skill 镶嵌 recipes in crafting.json: not verified whether the life-skill window still reaches them. Left out of the guide.

ENCHANT: data/v3/equipment_rules.json temporary_enchant, server/crates/server/src/v3_service/gear.rs (one at a time, not extendable). The bonus shares for 暴击率 and 减伤 are a quarter of the main value.

REPAIR: server/crates/server/src/v3_service/equipment.rs money_repair_equipped_and_bag; prices per grade match the workshop's 修理与额度 tab.

ALCHEMY AND FILTER: data/v3/economy_cycle.json. The effects of the 刷宝 and 战斗 pills were not checked in code, so the guide only names them. The 修器包 recipes are still in the data and are left out.

BAGS: Inventory::BAG_SLOTS (200) in server/crates/shared/src/models.rs; server/crates/server/src/v3_service/hand_over.rs (what moves over, KEEP_FREE 10, the swapped-off piece needs an ordinary place). Desktop shows both in one window (client/src/screen_ui/inventory/), the phone has a page of its own (v3_pages/vault.rs).

RECYCLE: data/items/equipment_recycle.json (money and 元神 per grade, chances) with recycle.rs; the equipment bag uses data/v3/equipment_rules.json recycle_yields. The two agree except for 法器: 1000 钱 + 1 元神 against 500 + 3. The guide uses the first, as client/crates/core/src/activity_hub/guide does. Filter rules: client/src/screen_ui/inventory/, server/crates/shared/src/v3/bag.rs.

TREASURE HUNTING: maps and 战力 data/v3/map_policy.json; rates, tides, pity data/v3/dynamic_rates.json; drop chances data/v3/equipment_rules.json; daily field caps data/v3/economy_cycle.json daily_core_caps; 打宝指南 client/src/screen_ui/map_guide/.

SPIRIT TIDE: luck_tide in data/v3/dynamic_rates.json; one map of the lower and one of the upper half of the list: resolve_luck_tide in server/crates/shared/src/v3/dynamic_rates.rs.

BOSSES: data/v3/world_bosses.json; the owner is the one character with the most damage (server/crates/shared/src/v3/world_boss.rs).

BEAST ALTAR: data/v3/pets_gacha.json (chances, pity, mythic_passives). Token sources: rewards/tables.rs, data/afk/activity_tasks.json, data/dungeons/trials.json, data/v3/dungeons_dailies.json, world_bosses.json, dynamic_rates.json.

SHOP: goods and prices of 藏珍阁 are data/v3/economy.json utility_shop (server/crates/server/src/shop.rs v3_utility_buy). The older cash prices in data/items/shops.json do not apply to it; shops.json still holds the NPC shops. TITLES: data/v3/titles.json, server/crates/server/src/v3_service/titles.rs.

PETS
- Capture: session.rs process_source_catch_with_rng_in (~16486): item kind 8 with same name, player.level >= monster level, skill level >= monster level/10, always succeeds (source_catch_succeeds_for_eligible_target "override never fails"), bag room; skill exp when (skill - lvl/10) < 3. Skill data/skills/生活/生活_捕捉.json max_level 10. Default quick bar F10 = 捕捉宠物 (data/skills/default_quick_bar.json, at least for 释家; assumed for all).
- Capturable list computed by (maintainer helper output, not in repo) (pets catalogue names ∩ population_by_map + by_map enemies, level from templates.json). 蓝灵兽 description says "完成特定任务所需要的宠物". Levels taken from first template with that name.
- Pet equip level: pets.rs source_item_level, equipment.rs equip_level_requirement + SOURCE_ASCENSION_REQUIREMENT_FLOORS. The starter 仙灵兽 (60 级, 忠诚 220) => 1.
- Extra wild pets: data/v3/pets_gacha.json extra_wild_pet_spawns. 神兽 regeneration: pet_mount/divine_regen.rs.
- Pet exp: pets.rs apply_combat_exp (pet_level < player level, threshold level^3*(class+1), faith +1 per level below 150).
- 宠物经验丹 script task\物品\宠物经验丹.txt AddPetExp(100000) – item description says 1万; script wins (10万). Unverified that AddPetExp is not scaled.
- Tame/revive: pets/services.rs relive_carried_pets, tame_carried_pets; 宠物商人 dialogue talk\杭州城\宠物商人.txt. 驯兽卷轴 is on the shelf of data/v3/economy.json utility_shop. 炼兽卷轴, 神兽卷轴 and 五行升华符 still have scripts but no confirmed source in 3.0, so the guide leaves them out.
- Sublimation: removed 2026-12-26 (crafting.rs sublimation_removed).
- Aptitude/spring/mount tier/upgrade: data/items/pet_mount_progression.json; trials: data/dungeons/trials.json; pet_mount/trials.rs entry messages (equip mount only).
- Pet death faith: pets/services.rs apply_death_faith_loss.

MOUNTS: data/items/mounts.json speeds (+1..+5, base 4, max 10, mounts.rs); session.rs ~18930 mount gates; session.rs knock_off_mount_after_hit_in (1 in 5). 坐骑商人 杭州城 (11148,9877)->(87,154).

STARTER: starter_pack/contents.rs (EXP_PILLS=3, 一次飞升丹 only, 仙灵兽), data/v3/economy.json permanent_scrolls, starter_pack/mount.rs; client/crates/core/src/daily_panel/explain.rs (仙灵兽 60 级, +5).
- "三次飞升丹 AddExp(96938888) 到 60 级" from docs/new-character-starter-pack.md (not re-verified in code). 经验丹 is not sold (not on the shelf in data/v3/economy.json utility_shop).

LEVEL/ASCENSION: shared formulas.rs SOURCE_TOP_LEVELS; ascension.rs source_upgrade_requirement 60+10n; 4th->90/5th->120 per docs/gameplay-overview.md §3 (not re-read in code). Kill exp/numen rule from same doc (combat.rs not re-read).

TELEPORT: task\物品\尺素仙笺.txt -> talk\主角\仙侣.txt (free trip to 故事老人, UseItem(0)); 驿站车夫 prices talk\杭州城\驿站车夫.txt; 土地卷轴 from the 打宝指南: data/v3/map_policy.json land_scroll_selectable, server/crates/server/src/v3_rules.rs land_scroll_entrance; right-click still runs talk\主角\土地卷轴.txt (华东/华中 lists). 秘境卷轴: data/v3/economy.json secret_realm_scroll, v3_service/session_action.rs. Prices of 回城符 and 逆回城符: data/items/shops.json normal/杭州城/符纸. 回城符 ReturnCity -> "最近的城市" per item description.
- 回城卷轴, 随机传送卷轴 (3.0 rules, not in the source): server/crates/server/src/travel_scrolls, data/operations/travel_scrolls.json; the mail to older characters: travel_scrolls/gift.rs; docs/design/travel-scrolls.md.
- Activity-map restrictions (no summon/random teleport, logout returns to city) from docs/design/pvp-duel-vendetta.md §1.2 (original rules; remake implementation not individually verified).

NAV: npc_task_marks/mod.rs + docs/npc-task-marks.md; client core reduce.rs AutoFindTask/AutoFindNpc (current map only); assistant/tasks/update.rs ("当前地图没有您要找的NPC或者此NPC不能自动查找"); tasks/npc_link.rs; phone PrimarySheets.gd tasks.autofind / query_go, SecondarySheets.gd map list (★ hasTask). Cross-map portal routing exists only in web-facade (web text client), not desktop/phone – not mentioned.
- Assistant toggles: client tr! strings incl. 自动捕捉 (assistant/capture.rs, config v13), phone AssistantSheet.gd (all pages). The 自动兑换 page is left out: the 藏仙 exchange is closed in 3.0. The assistant stops in 华中: data/v3/map_policy.json, v3_rules.rs.

PK: social.rs (RED_NAME_VALUE 3, PUNISH_LEVEL_GAP 5 => attacker more than 5 levels above a white victim => no punish, WANTED 20, data/social/pk.json prison 100); death.rs penalty_values / apply_pvp_death_penalty (drops: honor 1-2 -> 1 item via usize::from(honor>0)); 善缘果 script AddHonor(-1). 护身符 5万 and 替身符 6万 钱: data/v3/economy.json utility_shop. Feud level exemption for ascended chars: social.rs meets_feud_level. 善缘果 is not sold; its source was not traced.

MAILBOX: docs/mailbox.md + shared/src/mailbox/state.rs (CLAIMED_KEEP 30 d, MAX_KEPT 100, MAX 1000); senders session/instance.rs, session/trials.rs.

MARRIAGE: talk\杭州城\结缘仙子.txt, task\结婚\结为情侣.txt, 结婚.txt (via 情缘岛室内/桃花岛室内 情缘仙子), 月老 ring upgrade costs (only first 3 steps read; table labels 好感/金钱 shown in dialogue). Marriage flow not E2E-checked by me.

GUILD: guild.rs create (free, 4..10 GBK bytes, capacity level*10). VENDING/TRADE: vending.rs, direct_trade.rs constants (20 级, fee 2 钱/60 s, honor limit 20) + gameplay-overview §7. Opening a stall checks only nearby players on the same map (session/vending_handlers.rs, SOURCE_NEAR_PLAYER_X/Y). A valid licence waives this check. NPCs, pets and summons do not block stalls.

GATHERING: gathering.rs (dig/gather/peel tables), crafting.json operations list, life skill cap 10 (contract). "资源点有等级要求" from gameplay-overview §4.12.

DEATH: death.rs (finish_npc_death 20% wear, 免死丹 24 h and not in 华中, revive_cost 100/150 × level × (asc+1), floor 10%); "回城复活 -> 最近城市" assumed from source_return_destination name (not read). Trial/tower death return per docs/pet-mount-progression.md §4.

Not covered / open: exact phone revive options.
BATCH USE: server/crates/server/src/session/item_batch.rs (MAX_USES 200, stops at cap / full bag), eligible scripts in server/crates/server/src/task_ir/batch_use.rs; menu row client/crates/core/src/view.rs ITEM_MENU_BATCH_USE.

## alchemy-materials.md

Data of the live commit of 2026-12-28; numbers and coordinates were generated by script, not typed.
- Workshop recipes, fees, purifying, sand: data/v3/economy_cycle.json. Shop prices: data/v3/economy.json utility_shop (藏珍阁 and the three 杂货铺掌柜 of 杭州城).
- Healing: data/items/potion_scaling.json. Battle pills: their scripts in data/tasks/task_ir.json (1 hour). The effect_summary texts of economy_cycle.json promise more than the server does; do not copy them.
- What a node gives and its level: data/gathering/ (catalogue, peeling, herb_additions). Places: data/monsters/by_map.json; display = (x/128, y/64). The page names the cell of the densest group of start places that can be walked to (client obstacle grids).
- A used-up node and a dead monster come back at a random place of the same map, so a coordinate is only a hint; keep that sentence on the page.
- No 仙侣助手 in 华中, land scroll targets: data/v3/map_policy.json. Entrances: the portals of the map data.
- Life skill recipes of 炼丹 8–10: data/items/recipe_fixes.json over data/items/crafting.json. Since the server release after 2026-12-28 they take 阳起石, 云母石 and 金牙石 instead of 玄精石, 银星石 and 金星石, which nothing gives.
- The sentence that the recipe page in the game is not corrected yet goes away with the client release that corrects it.
- The game links to this page: guide/alchemy/ with the anchors 配方, 材料在哪里, 提纯, 灵砂 and 生活技能炼丹. The anchors come from the headings, so do not rename those.

## Links from the game

The windows of the game link to pages and headings of this guide. The one table is client/crates/core/src/guide_links/links.tsv; `site/build.py` stops when a page or heading in it does not exist. After renaming a heading, change the table too, and keep the old heading until the clients that point to it are gone.
