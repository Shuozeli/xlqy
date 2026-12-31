# 周活跃、赛季、成就与运营工具（第四批，2026-11-19）

对应设计 `docs/design/afk-quest-reward-design.md` 第 3.3 节（每周）、3.6 节（成就）、3.8 节（运营工具）、7.4 节（赛季奖励轨道）和第 10 节的决定 2、6、15、16。前几批见 `docs/rewards-core.md`、`docs/dungeon-instances-and-tower.md`、`docs/equipment-progression-v2.md`、`docs/pet-mount-progression.md`、`docs/afk-quests-and-offline.md`。

## 做了什么

| 系统 | 规则 | 代码 |
|---|---|---|
| 周活跃 | 本周每天活跃度的累计（每天封顶 100，只算实际加上的点数）；周一 00:00（服务器本地时间）清零；满 200/350/500 各领一个周宝箱 | `server/crates/server/src/goals/mod.rs`，`rewards/mod.rs` `add_points` |
| 赛季 | 4 周一季、免费、到期清零；赛季积分每 100 分升 1 级，共 50 级；新赛季开始时积分和领取记录清零，上一季没领的奖励作废 | `goals/mod.rs`，声明 `data/goals/weekly_season.json` |
| 强化保护 | 新物品。强化失败时自动消耗 1 个，本次不掉星；先于强化灵符使用（用了强化保护就不再消耗强化灵符） | `crafting.rs` `enhance_source_equipment`，`data/items/extension_items.json` |
| 成就 | 声明的一次性目标；达成时记下日期，领一次奖励（元宝、碎片、称号） | `goals/mod.rs`，声明 `data/goals/achievements.json` |
| 活动日历 | 每个已移植的每分钟脚本活动一行：开关、可选日期范围；倍率（打怪经验、打怪元神、全服经验） | `operations/calendar.rs`，声明 `data/operations/event_calendar.json`，分发 `world/source_activity_minute/events.rs` |
| GM 命令 | 查账本、撤销账本、全服发奖、立即开始/结束定时活动 | `session/operations.rs`，`operations/mod.rs` |

所有奖励都经 `reward_grant::grant_reward` 发放：写进奖励账本，元宝和其他系统共用每个角色每周 500 的上限（超出部分不发，账本记实际数）。

## 周活跃

- 活跃度每次实际增加（循环任务、在线、活动、首领、通天塔、灵兽谷/御风台、每日任务）时，同样的点数加到 `week_points`，同时按 1:1 加赛季积分。每天封顶后的点数不算。
- 周宝箱（建议值，决定 6）：

| 档位 | 内容 |
|---|---|
| 200 | 元宝 30、强化宝石 ×2、元神 100 |
| 350 | 元宝 50、强化宝石 ×3、洗练石 ×2 |
| 500 | 元宝 80、神器碎片 ×1、洗练石 ×3 |

- 账本来源 `weekly_activity:week=<周一日数> points=<档位>`。
- 活动大使「本周周常」页先显示本周活跃和三个宝箱状态，能领的宝箱作为选项（`weekly_chest:<档>`）排在通天塔选项前面；网页福利页有「周活跃」一节。

## 赛季

### 声明 `data/goals/weekly_season.json`

`format: xlqy-weekly-season`、`version: 1`。启动时校验，任何一项不对服务器不启动：

- 格式、版本、未知字段；
- 周宝箱 1–8 个、门槛递增且不超过 700；
- 赛季必须从周一开始、正好 28 天、编号递增且不重叠；
- 等级表必须正好是 1..=`max_level`（50）；每级都有奖励；
- 奖励物品必须在物品目录里（`RewardEntry::validate`）。

现在声明了 6 季：2026-11-16 起每 28 天一季（第一赛季 11-16 至 12-13，……第六赛季 2027-04-05 起）。两季之间没有赛季时，不累积积分，领取返回「当前没有进行中的赛季」。

### 积分来源（`sources`）

| 来源 | 积分 |
|---|---|
| 活跃度 | 每点 1 分 |
| 通天塔本周首通（真正通关，不含扫荡） | 每层 20 |
| 灵兽谷 / 御风台奖励次数 | 每次 20 |
| 每日任务完成 | 每个 10（它的活跃度另外换成积分） |

### 奖励轨道（50 级，第 L 级需要 L × 100 分）

| 等级 | 内容 |
|---|---|
| 10（大奖） | 无瑕升级宝石 ×5、完美升级宝石 ×5（仙器或神器 60→70 一件都够） |
| 25（大奖） | 70级神器碎片 ×5 |
| 40（大奖） | 强化保护 ×3 |
| 50（大奖） | 称号「赛季之星」、70级神器碎片 ×10 |
| 其他 | 依次轮换：强化宝石、元神、洗练石、铜钱、灵泉露、兽魂石、坐骑灵羽，数量随等级略增 |

- 领取：单级（`ClaimSeason` + 等级），或 `ClaimSeason` 等级 0 一次领完所有已达到、没领过的等级（全部成功才改动，每级写一行账本 `season.level:season=<季> level=<级>`）。
- 活动大使新增主菜单「赛季与成就」：赛季名、日期、积分、等级、下一级所需分数和大奖说明；有可领等级时出现「领取赛季奖励（N级）」。

## 强化保护

- 物品 `强化保护`（`item/extension/强化保护`，复制强化灵符的类型、图标和叠放规则，不能使用、不卖），只从赛季第 40 级获得。
- 强化失败且这一星会掉星时：先找物品栏里的强化保护，有就消耗 1 个，星数不变，提示「使用1个『强化保护』，本次强化不掉星。」；没有才走原版强化灵符（减少 1 步损失）。
- 强化保底（决定 15）照常累积。
- 任务脚本里的强化结果（`TaskCraftResultEffect.consumed`）会列出「强化保护×1」。

## 成就

### 声明 `data/goals/achievements.json`

`format: xlqy-achievements`、`version: 1`。校验：格式、版本、未知字段、编号只能是 ASCII 字母数字下划线且不重复、名称和分类非空、目标大于 0、条件种类已知、奖励物品存在。

### 条件种类

| 种类 | 进度从哪里来 |
|---|---|
| `enhance_star` | 穿戴装备（不含宠物）的最高强化星数 |
| `equipment_level` | 穿戴装备（不含宠物）的最高需求等级 |
| `ascension` | 飞升阶段（五飞 = 5） |
| `tower_floor` | 通天塔历史最高层 |
| `cycle_tasks` | 第四批开始累计的循环任务次数（每次把 `Day/循环活动` 换成活跃点时同时累计） |
| `ghost_king_kills` | 攻城「幽冥鬼王分身」击杀数（有击杀资格的击杀，`rewards::credit_kill`） |
| `maze_clears` | 黄鹤楼地宫完成次数：原版脚本 `迷宫经验奖励.txt` 的 `mgcs` 完成时把 `Day/黄鹤楼地宫` 加 1，每天最多算一次 |
| `pet_aptitude` | 出战宠物资质 |
| `mount_tier` | 坐骑的阶 |
| `refine_gold_line` | 穿戴装备上「传说（金）」洗练属性条数 |

### 现有成就（17 个）

强化 10/13/16 星；装备 70/80/90 级；五飞；通天塔 10/20/30 层；循环任务 100/1000 次；攻城击杀幽冥鬼王分身；完成黄鹤楼地宫；宠物资质 10 级；坐骑 10 阶；洗出传说属性。奖励以元宝、神器碎片 / 70 级神器碎片、称号为主（称号进 `PlayerState.tower.titles`，和通天塔称号一起显示）。

- 什么时候判定：打开福利页、和活动大使说话或回应、领取时。达成后记录日期，之后即使装备换掉也算已达成。
- 领取：`ClaimAchievement` + 成就编号；账本来源 `achievement:<编号>`，称号另写 `achievement.title:<称号>`。
- 活动大使「赛季与成就」页最多列 5 个可领的成就（`achievement:<编号>`），其余在网页福利页领。

## 协议（`schema/protocol/welfare.fbs`，只追加）

- `WelfareAction` 加 `ClaimWeekly = 3`（`tier` 0..2）、`ClaimSeason = 4`（`tier` = 等级，0 = 全部）、`ClaimAchievement = 5`。
- `WelfareResult` 加 `NotReached = 9`、`NoSeason = 10`、`UnknownKey = 11`。
- `C2sWelfareRequest` 末尾加 `key:string`（成就编号）。
- 新表 `WelfareWeeklyChest`、`WelfareSeasonLevel`、`WelfareAchievement`。
- `S2cWelfareStatus` 末尾加：`week_points`、`weekly_chests`、`season_active`、`season_id`、`season_name`、`season_start_day`、`season_end_day`、`season_points`、`season_level`、`season_level_max`、`season_points_per_level`、`season_levels`、`achievements`。旧客户端不读这些字段。
- 共享模型 `C2sMsg::WelfareRequest` 多了 `key` 字段。

## 网页端

福利页在「本周元宝」之后新增三节（`web-companion/src/ui/welfare/WelfarePanel.tsx`）：

- **周活跃**：本周活跃、周一重置说明、三个宝箱（领取 / 已领 / 未达到）。
- **赛季**：名字、日期、「结束后未领取的奖励作废」、积分、等级、到下一级的进度条、50 级列表（大奖标「大奖」），「全部领取」。
- **成就**：按分类分组，名字、进度、说明、奖励，领取 / 已领取 / 进行中。

WASM 门面新增 `welfare_claim_weekly(tier)`、`welfare_claim_season(level)`（0 = 全部）、`welfare_claim_achievement(id)`；`PlayView.welfare` 增加对应的扁平字段（并行数组，状态 0 未达到 / 1 可领 / 2 已领）。桌面端没有新面板，用活动大使对话。

## 存档

- `PlayerState.goals`（新，`shared/src/goals/mod.rs`，`schema_version: 1`）：`season_id`、`season_points`、`season_claimed`（第 L 级 = 第 L−1 位）、`achievements`（编号排序、唯一：编号、达成日、是否已领）、`cycle_total`、`ghost_king_kills`、`maze_clears`、`maze_day`。字段缺失（旧存档）时用默认值；版本不对、未知字段、编号未排序或重复、没有赛季却有积分时读档失败（fail closed）。
- `PlayerState.welfare` 加 `week_points`、`week_chests_claimed`（旧 schema 1 记录没有时按 0 读入；宝箱位图越界、周活跃超过 700 时读档失败）。日切换时保留，周切换时清零。
- 存档信封版本不变。

## 运营工具

### 活动日历 `data/operations/event_calendar.json`

`format: xlqy-event-calendar`、`version: 1`。

- `events`：每个已移植的每分钟脚本活动必须正好出现一次，`enabled` 加可选 `from`/`to`（含两端，服务器本地日期）。不在日期范围或关闭时，这一分钟不调用这个活动的移植代码。编号：`chu_xie` 万邪岭除邪、`qi_xing_dong` 七星洞二层、`chu_cao` 锄草、`fang_huo` 赶走放火人、`guai_ren` 杭州城怪人、`song_li` 居民送礼、`jin_zhu` 小金猪·灵鼠、`nian_shou` 驱赶年兽、`wu_xing` 五行妖王、`kao_yan` 神魔大考验、`monster_siege` 怪物攻城、`maze` 黄鹤楼地宫、`trial` 试炼幻境、`hua_yu_evening` 花雨洞（20 点）、`hua_yu_noon` 花雨洞（13 点）、`wu_du` 五毒虫王、`wu_yi` 农田保卫战、`global_exp` 全服经验。`question` 知识竞赛随答题一起在 2026-11-19 删除，声明里再写这个编号会被当作未知编号拒绝启动。
- `multipliers`：`kind` 为 `kill_exp`（打怪经验，在原版双倍/三倍经验之后乘）、`kill_numen`（打怪元神）、`global_exp`（全服经验 `AddExpToAll` 的数值）；`percent` 100–500；可选日期范围和 `weekdays`（如周末 `["sat","sun"]`，空 = 每天）。同类多个生效时取最大。现有声明：「周末双倍经验」（关闭，打开 `enabled` 即可）、「元旦元神加成」2027-01-01 至 01-03 打怪元神 150%（关闭：一只怪给 1 点元神，多出的半点会舍去，打开也没有效果）。
- 校验：格式、版本、未知字段、未知或缺少的活动编号、重复、日期格式、倒置的日期范围、倍率范围，任何一项不对服务器不启动。没有声明时（测试）所有活动照原版运行、没有倍率。
- 分发：`World::run_source_minute_events` 按原版 `Main` 顺序逐个调用（除邪、七星洞、城镇活动、攻城、地宫、试炼/花雨洞、五毒虫王/农田、全服经验）。

### GM 命令（只限 GM 账号：`account_kind != 0`，或调试模拟服务器）

在聊天框输入（也可以用 `/gm` 开头）：

| 命令 | 作用 |
|---|---|
| `/运营 账本 <角色> [条数]` | 这个角色最新的账本记录（默认 10 条，最多 50），每行 `#编号 日期 来源 数量` |
| `/运营 撤销 <角色> <编号>` | 撤销一行账本：从角色身上收回铜钱、元神、元宝（同周还会退回元宝周额度）、物品栏里的物品和称号，收不全的列为「未收回」；写一行撤销记录 `revoke:<编号>`（数量为负数，物品列为收回的物品）。消耗记录和撤销记录不能撤销，同一行只能撤销一次。角色必须在线（效果在角色自己的会话里执行）；GM 撤销自己的记录时直接执行 |
| `/运营 全服奖励 元神\|铜钱\|元宝 <数量>`、`/运营 全服奖励 物品 <名字> <数量>` | 发给所有在线角色；每个角色在自己的会话里经 `grant_reward` 发放，账本来源 `gm.grant_all:id=<时间>-<序号> by=<GM>` |
| `/运营 活动 列表` | 今天每个活动的状态（开启 / 关闭 / GM开启中 / GM已结束）和倍率 |
| `/运营 活动 开始 <编号或名字>` | 立即开始：从这个活动自己的开始时间重放它的时间窗（时间 = 开始时间 + 已过时间；攻城、地宫按最近一个周日），窗口过完后执行一次结束分支 |
| `/运营 活动 结束 <编号或名字>` | 立即执行结束分支，并在今天它原本的时间窗结束前不再运行 |

- 账本查询：有存储时查持久化账本（`db::reward_ledger`）；没有存储的测试和本地开发用本进程最近 512 行（按位置编号）。
- 跨角色的效果走已有的每角色远程事件通道（`RemoteRecallSessionEvent::Operations`），和副本传送一样。

## 修复的不稳定测试

`world::tests::floor_lifecycle_advances_only_on_the_global_ten_second_pass` 原来断言地图频道收到的第一条消息就是地面物品消失；90 次世界计时会经过每分钟脚本，在某些本地时间（例如整点活动开始）会先收到活动的世界广播。现在只看地面物品消息，其他广播忽略。用 11 个不同时区（`TZ=Etc/GMT+12` 到 `Etc/GMT-14`、`Asia/Kolkata`、`Asia/Kathmandu`）运行都通过。

## 测试

- `server/crates/server/src/goals/declaration.rs`：生产声明能读、大奖等级内容、未知版本 / 不是周一 / 重叠赛季 / 缺等级 / 未知条件 / 未知物品 / 重复成就 / 未知字段都拒绝。
- `server/crates/server/src/goals/tests.rs`：活跃度 1:1 进周活跃和赛季、封顶部分不算、周一清零、周内跨日保留、周宝箱领取和账本、门槛不够拒绝、第 10 级升级宝石、超过等级拒绝、一键全领、新赛季清零（未领作废）、没有赛季、通天塔/试炼/委托积分、强化成就、成就领取和称号只领一次、未达成和未知成就、鬼王分身、循环任务累计、地宫一天一次、金色洗练、状态内容。
- `server/crates/server/src/crafting.rs`：强化保护在失败时保星、先于强化灵符、审计文字。
- `server/crates/server/src/session/welfare_tests.rs`：活动大使「本周周常」领周宝箱并写账本、「赛季与成就」列出并领取成就、`C2sWelfareRequest` 按编号领成就、周宝箱未达到的提示；主菜单多了「赛季与成就」。
- `server/crates/server/src/db/goals_tests.rs`：存档往返、旧存档默认值、未知版本、未知字段、宝箱位图越界。
- `server/crates/server/src/operations/calendar.rs`：生产声明、关闭的活动、日期范围、周末倍率、默认日历、未知/缺少编号、未知版本、倍率越界、倒置日期、编号解析。
- `server/crates/server/src/world/source_activity_minute/events.rs`：日历关闭时不运行、开启时按真实时间运行、GM 开始在活动时间外重放、GM 结束执行结束分支并暂停、全服经验倍率、周日活动日期。
- `server/crates/server/src/operations/tests.rs`、`session/operations/tests.rs`：撤销收回和撤销记录、不足时记未收回、撤销称号、消耗记录不能撤销、发奖参数；非 GM 拒绝、账本列表、撤销自己的记录、不能重复撤销、撤销在线角色走会话、离线拒绝、全服发奖到每个会话并写账本、未知物品拒绝、活动开始/结束/列表、普通聊天不受影响。
- `server/crates/shared/src/goals/mod.rs`、`shared/src/welfare/tests.rs`、`client/crates/wire/src/welfare.rs`、`web-facade` 投影、`web-companion/test/ui_welfare.test.tsx`：存档结构、协议往返、投影和网页界面。
- 运行时 JSON 清单 `runtime_json_ratchet` 登记了 `goals/declaration.rs` 和 `operations/calendar.rs`（上限 136 → 142）。
