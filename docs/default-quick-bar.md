# 新角色默认快捷技能栏（F1–F10）

用户决定（2026-11-16），与原版不同：原版新角色的 `m_QuickSkill` 全空，本版本在
创建角色时按门派预置 10 格常用技能。F1（槽 0）同时是右键默认技能。

## 布局

| 键 | 释家 | 道家 | 儒家 |
|---|---|---|---|
| F1 | 鸠摩罗什刃 `释家/密宗/006` | 万仞穿心 `道家/剑术/015`（L62，耗怒气） | 烽火无尽 `儒家/火系/011` |
| F2 | 变易法空刃 `释家/禅宗/006` | 灭魔神雷 `道家/咒术/013` | 火欲轮华 `儒家/火系/010` |
| F3 | 须弥显圣刃 `释家/武道/005` | 天降怒雷 `道家/咒术/005` | 牧野流星 `儒家/火系/002` |
| F4 | 极乐通天斩 `释家/武道/008` | 飞剑追魂 `道家/剑术/006` | 燎原十方 `儒家/火系/013` |
| F5 | 大日如来刃 `释家/武道/010` | 索命一剑 `道家/剑术/001` | 光芒冰晶 `儒家/冰系/006` |
| F6 | 光明正气刃 `释家/禅宗/008` | 乾坤符 `道家/符术/001` | 雪漫苍穹 `儒家/冰系/013` |
| F7 | 斗神附体 `释家/武道/013` | 天罡符 `道家/符术/004` | 心斋百念 `儒家/火系/007` |
| F8 | 五合升华 `释家/武道/011` | 地煞符 `道家/符术/003` | 心火之怒 `儒家/火系/004` |
| F9 | 佛陀引路 `释家/武道/009` | 青龙气 `道家/剑术/003` | 光影流行 `儒家/火系/009` |
| F10 | 捕捉宠物 `生活/捕捉` | 捕捉宠物 `生活/捕捉` | 捕捉宠物 `生活/捕捉` |

F1–F6 都是攻击技能，F7–F9 是增益，正好对应仙侣助手的默认分配（见下）。
灵台幻火不放（用户：玩家不用）。

## 声明与校验

`data/skills/default_quick_bar.json`（`format: xlqy-default-quick-bar`，
`schema_version: 1`）。服务端启动时由 `SkillCatalogue::load_required` 读取并校验，
任何一项不合格都拒绝启动：

- 未知 format/版本、未知字段（`deny_unknown_fields`）；
- 门派不是 释家/道家/儒家、门派重复或缺失；
- 每个门派必须正好 10 格，`key` 依次为 F1…F10；
- 技能 id 不在技能目录、显示名与目录不符、属于其他门派（`生活` 共享技能除外）；
- 被动技能、生活技能（`active_cast_rejection`）、没有可用等级的技能；
- 同一门派重复放同一技能。

声明只用于服务端内部，不经任何网络接口提供；客户端照常从 FlatBuffers 玩家状态
拿到快捷栏。

## 何时填写

只在 CreateChar（`session/new_character.rs` `onboard`）里、新手脚本授予技能之后填一次：

- 角色没有这个技能（任何等级都没有）的格子留空；
- 快捷栏已有内容时拒绝填写，不会覆盖；
- 登录、迁移、任务脚本都不调用，已有角色（包括快捷栏为空的旧角色）不补填。

2026-11-18 起新角色是原版 1 级白名（见 `docs/new-character-starter-pack.md`），创建时得到本门派
和生活的全部技能：1 级门槛已达到的为 1 级，其余为 0 级。所以默认快捷栏照样填满；0 级技能
在快捷栏上不能施放（没有可施放的等级行，助手也会跳过），到解锁等级在技能窗口学会后即可使用。
仙侣助手场景测试用 `fresh.trained_to_level` 把新角色练到指定等级三转并学会门槛内的技能。

## 仙侣助手

新角色的助手配置（`db.rs` `source_assistant_config`，原版 `Assistant.cpp:139-148`
`ItemIndex` 0–9）：攻击技能 1–6 = F1–F6，辅助技能 1–4 = F7–F10，均为开启。所以
新角色直接开启助手就会用 F1 攻击。已保存的助手配置不改。客户端技能页对服务端
从未保存过的行显示同样的原版默认键（之前显示「未配置」）；有保存但没有键的旧行
仍显示「未配置」。

辅助技能 4 默认是 F10（捕捉宠物），与原版默认一致。原版 `AutoSkill`
（`Assistant.cpp:1312-1336`）把辅助技能施放在自身坐标（`UseSkill(Index, m_X, m_Y)`），
捕捉在自身位置不可能抓到怪，之前助手每 30 秒白放一次。现在辅助行一律不会对自身
施放「需要敌方目标」的技能（捕捉 func 19，或目标为 `ENTITY` 的攻击/削弱技能，
`SkillObservation::requires_enemy_target`）；自身周围范围技能照旧。

### 没有攻击技能时自动加载默认技能（本版本新增，原版没有）

助手的攻击行引用 F 键。转职会清空快捷栏，原来的攻击行还在，角色却可能没有可放的技能。
服务端在 `server/crates/server/src/assistant/default_attack.rs` 里处理这种情况。

- 只有攻击行和辅助行都保留初始设置，快捷栏全空或与本门派默认栏完全一致时，才允许自动加载。
  修改过快捷键、施放间隔、技能条件或任一行开关，助手都会保留原设置。过滤名单等其他页的修改不影响判断。
- 自动打怪需要攻击技能。采集、挖矿和剥取也可以用攻击技能还手。只开拾取时不加载。
- 开始时，如果没有一行能在资源满时施放已学的本门派攻击、削弱、捕捉或召唤技能，助手尝试加载默认攻击。
  运行中要连续 5 次判断都没有可用技能才尝试加载。
- 快捷栏全空时恢复本门派默认快捷栏。助手按资源上限能否支付、是否单体、F 键顺序选取已学的攻击技能。
  加载后推送 `SkillList` 和系统消息。只有攻击行变化时才增加配置版本并推送 `AssistantConfigChanged`。
- 全部攻击行关闭时，开始、运行和重新登录都不会打开它们。宠物或召唤物可以代打。
  系统用目标生命和己方伤害记录判断战斗进展。攻击范围内持续 10 秒没有进展且有明确阻碍时才提醒，
  同次挂机的异常提醒至少间隔 5 分钟。

**普通攻击**：攻击行至少开着一行，但现在一个技能也放不起（法力、体力、怒气不够）时，助手走到怪旁边
用普通攻击打，和玩家自己点怪一样；有技能放得起了就换回技能。只是在等冷却或间隔时不算
（`Intent::BasicAttack`）。攻击行全关时不会普通攻击。自动打坐先于打怪判断：新角色默认开着，
法力、体力低于 20% 会先去打坐。怪旁边没有更近的空位时（`stuck_beside`），站在原地就打。

### 自动捕捉（本版本新增，原版没有）

原版仙侣助手没有任何捕捉宠物功能（`Assistant.dfm` 基本功能里没有对应复选框，
`Assistant.cpp` 的 AutoAttack/AutoUseSkill 只放攻击技能行）。本版本在「基本设置 →
基本功能」第四行右侧（`GroupBox1` 空位 288,96）新增「自动捕捉」复选框，默认关闭
（新角色同样关闭，捕捉会放过可抓的怪，影响练级）：

- 只作用于「自动打怪」选中的目标，「打怪过滤」名单即捕捉名单；
- 目标满足服务端捕捉规则（怪物名对应宠物物品、玩家等级 ≥ 怪物等级、捕捉技能
  等级 ≥ 怪物等级 / 10；无血量限制和概率）时，进入攻击距离后对它施放已学的
  捕捉宠物，而不是用攻击技能打死它；捕捉冷却中只追随不攻击；
- 不满足规则的怪（例如等级太高、捕捉技能等级不够、不是宠物）照常打；
- 背包没有空格（捕到的宠物是一件新物品）时不尝试捕捉，照常打；
- 捕到的宠物照常记入助手统计的「获得物品」；
- 目标会被捕捉期间（可以施放或等捕捉冷却），助手不派宠物/召唤兽打它，而是让它们放开这个目标（`ReleaseCompanions`）；捕到后或目标不再符合条件时恢复原版的同目标协同；
- 配置版本升到 13（`auto_capture`，FlatBuffers `AssistantConfig.auto_capture`），
  v1–12 存档读入时视为关闭，旧版本声明开启则拒绝（fail closed）；导出的 cfg 写
  `[基本设置]自动捕捉`，原版 cfg 没有此键时为关闭。

代码：`server/crates/server/src/assistant/capture.rs`、`assistant/combat_driver.rs`
`select_attack`、`assistant/skill_selection.rs`；客户端
`client/src/screen_ui/assistant/basic/view.rs`。

## 测试

- `server/crates/server/src/assistant/default_attack/tests.rs`：加载规则；
  `session/assistant_default_attack/tests.rs`：客户端收到的数据帧；场景
  `default-attack-*`、`ordinary-attack-*`：三个门派、转职后、自己的设置不变、1 级、没有法力；
- `server/crates/server/src/default_quick_bar/tests.rs`：生产声明可加载，各类声明
  错误被拒绝，未学/等级不够的格子留空，已有内容的快捷栏不被覆盖；
- `session/new_character/tests.rs`：三门派、两种性别的新角色正好得到上表；助手默认
  映射到快捷栏；重新登录不改已有角色的快捷栏（含空栏）；
- `session/starter/tests.rs` `level_eighty_starter_skips_skills_gated_above_its_level`；
- 助手场景 `fresh-character-default-f1-attack`（真实创建流程 + 未改动的默认助手配置，
  用 F1 烽火无尽打死野兔）；
- 客户端 `screen_ui/assistant/skill_page_tests.rs`。
- 自动捕捉：`assistant/source_capture_tests.rs`（目标选择、背包满、等级不符、冷却、
  辅助行不自放）、`assistant/profile/tests.rs`（v12→v13 迁移）、助手场景
  `capture-catches-capturable-pet`、`capture-skips-when-bag-full`、
  `capture-fights-uncapturable-monster`、`capture-holds-pet-off-the-target`（带雪刃虎，宠物不打野兔、捕捉成功）、`default-f10-support-never-self-casts-catch`；
  客户端 `screen_ui/assistant/basic/tests.rs`
  `auto_capture_checkbox_sits_right_of_life_display_and_emits_a_typed_edit`、
  `assistant/basic/tests.rs`、`assistant/config_file/tests.rs`。
