# 奖励核心（第一批，2026-11-19）

对应设计 `docs/design/afk-quest-reward-design.md` 第 2、3.3、3.4、3.5、3.7、6.1、7.4 节和第 10 节的决定 2、3、5、6、12。本文说明已经做了什么、数据存在哪里。

## 做了什么

| 系统 | 规则 | 代码 |
|---|---|---|
| 活跃度 | 每天 100 点封顶，跨日（服务器本地日历日）清零 | `server/crates/server/src/rewards/mod.rs` |
| 活跃宝箱 | 20/40/60/80/100 点各一个，每个每天领一次；每个账号每天最多 2 个角色能领（决定 5） | `rewards/mod.rs` `claim_chest`，`rewards/tables.rs` |
| 签到 | 每月日历，每天一次，不能补签；本月累计 7/14/21/28 天各有一次额外奖励 | `rewards/mod.rs` `sign_in` |
| 元宝来源 | 80 点宝箱、累计签到（7/14/21/28 天 50/80/120/200），以及通天塔（历史首达、周排行，经 `reward_grant::grant_reward`）；除累计签到外所有元宝共用每个角色每周 500 的上限（周一 00:00 重新计算），超出部分不发、领取提示写明「本周元宝已达上限，N元宝未发放」，账本记实际发放数。累计签到按月发放，不受周上限限制、也不计入（2026-11-22） | `rewards/mod.rs` `grant_item_gold` |
| 满级经验转元神 | 到达本阶段等级上限后，获得的经验按 10 万经验换 1 元神，零头按角色保留；一次奖励升到上限时，超出上限等级起点的经验同样换成元神（2026-11-22）；上限时的经验丹仍然拒用、不参与转化（决定 3）；上限时脚本 `AddExp` 在系统频道报「等级已达上限，N经验转为元神储备（零头/100000）」，转出的元神随 S2cAttrUpdate 下发（决定 29，2026-11-23） | `server/crates/shared/src/formulas.rs` `add_exp`，`shared/src/welfare/state.rs` |
| 奖励账本 | 以上每一笔发放都写一行；通天塔奖励、称号，洗练和锻造神器的消耗也写进来（见下面"账本来源"），GM 和测试可以查 | `rewards/ledger.rs`，`db.rs`，`reward_grant.rs` |
| 活动大使 | 杭州城游戏推广员改名活动大使，删掉全部旧选项，菜单由服务端按当天数据生成（决定 12） | `rewards/ambassador.rs`，`rewards/schedule.rs` |
| 网页端福利页 | 活跃度、宝箱领取、签到日历、本周元宝 | `web-companion/src/ui/welfare/WelfarePanel.tsx` |

### 活跃点来源

| 行为 | 点数 | 怎么判断 |
|---|---|---|
| 循环任务每完成一次 | 5（每天最多 10 次，共 50） | 原版脚本每完成一次把 `Day/循环活动` 加 1；每条命令提交后和每分钟对账一次，只把新增的次数换成点数（特殊奖励脚本把它设成 11，也只算 10 次） |
| 在线每满 1 小时 | 5（每天最多 10） | 每秒效果计时器在整分钟累计在线秒数 |
| 参加定时活动 | 10（每天一次） | 击杀每分钟脚本活动刷出的怪（金猪、灵鼠、年兽、青牛和牛精、五毒虫王、天兵、怪人现形、攻城、地宫鬼魅，以及各活动首领和护卫） |
| 手动击杀世界首领 | 10（每天一次） | 七星洞、试炼幻境、花雨洞、五行妖王、万邪岭邪灵瘟王的首领；击杀时仙侣助手没有运行才算手动 |
| 通天塔 | 10（每天一次） | 当天真正打通至少一层（击败本层首领，会话收到 `FloorCleared`）；扫荡不算。`rewards::credit_tower_clear`，存档字段 `tower_points` |
| 灵兽谷 / 御风台 | 10（每天一次，两者任选） | 当天第一次通关任一个（会话收到 `TrialCleared` 并发奖）。`rewards::credit_trial_clear`，存档字段 `trial_points`（见 `docs/pet-mount-progression.md`） |
| 每日任务 | 每个 35（3 个，封顶在每天 100） | 完成一个每日任务时 `rewards::credit_commission` 记点（`afk::daily`，见 `docs/design/daily-tasks-v2.md`） |

怪物分类写在 `server/crates/server/src/world/source_activity_minute/mod.rs` 的 `welfare_kill_class`，直接引用各活动的刷怪表。

### 宝箱和签到内容（2026-11-22 加厚，藏珍阁同时停卖宝箱钥匙）

| 档位 | 内容 |
|---|---|
| 20 点 | 铜钱 30000、元神 30、今日五行宝箱钥匙 ×1 |
| 40 点 | 强化宝石 ×2、随机属性宝石 ×1、当天的神器碎片 ×1（每 3 天有 1 天）|
| 60 点 | 强化幸运符 ×1、洗练石 ×2、今日五行宝箱钥匙 ×1、元神 50 |
| 80 点 | 强化宝石 ×3、随机属性宝石 ×1、遗落宝箱钥匙 ×1、元宝 20 |
| 100 点 | 当天的神器碎片 ×1（不在 40 点宝箱的日子）、洗练石 ×3、随机属性宝石 ×2、遗落宝箱钥匙 ×1，1/10 概率再给 70级神器碎片 ×1 |
| 每日签到 | 仙币 50000、元神 50、强化宝石 ×1、随机属性宝石 ×1 |
| 累计 7 天 | 元宝 50、强化宝石 ×3、洗练石 ×2、随机属性宝石 ×2、遗落宝箱钥匙 ×1 |
| 累计 14 天 | 元宝 80、强化幸运符 ×2、洗练石 ×3、随机属性宝石 ×3、遗落宝箱钥匙 ×2 |
| 累计 21 天 | 元宝 120、强化宝石 ×5、洗练石 ×3、随机属性宝石 ×3、遗落宝箱钥匙 ×2 |
| 累计 28 天 | 元宝 200、神器碎片 ×2、洗练石 ×5、随机属性宝石 ×5、遗落宝箱钥匙 ×3 |

几个占位名在领取时才落成真实物品（`rewards/tables.rs` `Reward::resolved`）：

- **随机属性宝石**：每颗按 `data/items/equipment_inlay.json` 的权重从 19 种单属性宝石里抽一种（和 `RewardEntry::RandomInlayGem` 同一个抽法）。
- **今日五行宝箱钥匙**：服务器本地日历日编号（`inventory::source_local_day`，和每日清零同一个日子）对 5 取余，0–4 依次是金、木、水、火、土宝箱钥匙；同一天所有角色拿到同一把。福利页和活动大使显示的宝箱说明直接写当天那把钥匙的名字。

- **`day-fragment/40`、`day-fragment/100`**（2026-12-17）：两个宝箱合起来每天 1 个神器碎片。日编号能被 3 整除的那天放在 40 点宝箱，其余两天在 100 点宝箱；不在自己宝箱的那天这一格不存在，福利页也不显示。拿满 100 点的玩家总数不变，只到 40 点的玩家每周约得 2.3 个（原因见 docs/design/afk-quest-reward-design.md 第 11 节）。

账本和领取提示只记真实物品名，来源键（`activity_chest:<点数>`、`sign_in`、`sign_in_milestone:<天数>`）不变。元宝周上限 500 不变，但累计签到（每月合计 450）自 2026-11-22 起不受周上限限制；80 点宝箱每天 20，超过部分不发并在提示里写明。

洗练石（装备成长 v2 的洗练材料，藏珍阁不卖）的全部来源：上表的 60/100 点宝箱和累计签到，加上通天塔每周首通和周结算宝箱（见 `docs/dungeon-instances-and-tower.md`）。

宝箱钥匙：藏珍阁「钥匙」页（金/木/水/火/土/遗落宝箱钥匙）整页下架，藏珍阁菜单也去掉「钥匙」一行（`data/items/shop_changes.json` 的 `removed_pages`，菜单由 `task_ir/cash_menu_pages.rs` 跟着改，见 `docs/shop-changes.md`；`data/items/shops.json` 仍是原版逐字副本）。钥匙改由上表、怪物掉落和活动脚本获得；钥匙物品定义和开宝箱逻辑不变。客户端活动中心「玩法介绍」页有宝石镶嵌和宝箱钥匙的说明。

- 所有物品都是绑定（认主）的，防止多开角色把奖励转给主号。
- 宝箱和签到是"全有或全无"：背包放不下就拒绝，什么都不改。
- 元宝超过本周上限时只发到上限，账本记实际发放数。
- 物品名都在物品目录里，测试 `rewards::tests::reward_items_exist_in_the_catalogue` 会检查。

### 活动大使菜单

对话用现有的 `S2cDialogueNode` / `C2sDialogueResponse`，没有新增对话协议。服务端在 `World::ambassador_dialogues` 记录每个角色打开的菜单，回应时校验交互号、节点号、选项和距离，不对就结束对话。

| 选项 | 内容 |
|---|---|
| 今日日常 | 循环任务今日完成次数、今日每日任务进度、正在进行和稍后开始的定时活动 |
| 本周周常 | 怪物攻城、黄鹤楼地宫、通天塔（全天开放、周一 00:00 重置）；另显示通天塔本周最高层和能不能扫荡，可以直接"进入通天塔"或"一键扫荡" |
| 活跃度与福利 | 活跃度、各宝箱状态、本周元宝；可以直接领宝箱、签到 |
| 进入通天塔 | 通天塔页：本周最高层、历史最高层、下次从第几层开始、扫荡范围；选项"进入通天塔（第 N 层）"、能扫荡时"一键扫荡（至第 M 层）"、返回。进入调用 `session::instance::enter_tower`，成功就关闭对话并传送；被拒（摆摊、死亡、组队非队长、已在副本等）时把原因作为对话文字显示，继续后回到通天塔页。扫荡结果同样显示在对话里。打开菜单前先做通天塔周结算（`refresh_tower_progress`） |
| 灵兽谷与御风台 | 两个宠物/坐骑副本的今日奖励次数和三档难度入口（第二批，见 `docs/pet-mount-progression.md`） |
| 灵兽使者（灵泉、资质、升阶） | 灵泉天数兑换（限时，2026-11-19 改）、宠物资质、坐骑升阶（第二批） |
| 活动日历 | 今天全部定时活动的时间表（`rewards/schedule.rs`，按运营活动日历 `operations::calendar` 过滤：关闭的活动不列，`always_open` 的七星洞二层、花雨洞二层显示「全天开放」）。同一张表随 `S2cWelfareStatus.calendar` 发给客户端活动中心。知识竞赛（12:30、19:30）随答题在 2026-11-19 删除，重阳登高（没有刷怪流程）在 2026-11-22 删除 |

数据文件里的名字也改了：`data/monsters/*.json`、`data/npcs/*.json`、`data/dialogues/catalogue.json`；对话文件改为 `data/dialogues/maps/杭州城/活动大使.json`，标明菜单由服务端生成。原版 `talk\杭州城\游戏推广员.txt` 脚本仍在任务 IR 里（来源校验），但不会再被调用。

## 数据

### 角色存档：`PlayerState.welfare`

在玩家存档的 JSON 信封里（`db.rs`，存档版本仍是 10）。字段缺失（旧存档）时用默认值；`schema_version` 必须是 1，计数越界或版本未知时读档失败（fail closed）。

| 字段 | 含义 |
|---|---|
| `schema_version` | 1 |
| `day` | 日计数所属的日历日（1970-01-01 起的天数，服务器本地时间） |
| `points` | 今日活跃度（≤100） |
| `cycle_counted` | 已换成点数的循环任务次数（≤10） |
| `online_secs` / `online_points` | 今日在线秒数、在线得到的点数 |
| `tower_points` | 今日通天塔点数（0 或 10）；第一版 schema 1 存档里没有这个字段时按 0 读入 |
| `event_points` / `boss_points` / `commission_points` | 各来源今日点数 |
| `chests_claimed` | 已领宝箱位图（第 t 位 = 第 t 档） |
| `sign_month` / `sign_mask` / `sign_milestones` | 签到月份 YYYYMM、已签日期位图（第 d-1 位）、已发的累计奖励位图 |
| `week` / `week_item_gold` | 本周周一的日数、本周已发元宝 |
| `cap_exp_remainder` | 满级后攒着、还不够 1 元神的经验 |
| `cap_numen_unledgered` | 已经转成元神、还没写进账本的数量（每分钟写一行） |

发放先挂在角色的内存字段 `pending_grants`（不存盘）。命令提交后（`handle_authenticated_input` 末尾、每次循环开头、效果计时器开头）才交给账本；命令回滚时整个角色恢复成之前的副本，挂着的发放也一起丢掉，所以账本不会记回滚的奖励。

### 奖励账本 `reward_ledger`

本地 SQLite（`XLQY_STORAGE_URL=sqlite:...`）存储版本从 1 升到 2，打开旧库时在同一个写事务里自动迁移：

```sql
CREATE TABLE reward_ledger (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at_unix_ms INTEGER NOT NULL,
    account TEXT NOT NULL,
    character TEXT NOT NULL,
    source TEXT NOT NULL,      -- activity_chest:<点数> / sign_in / sign_in_milestone:<天数> / exp_to_numen
    day INTEGER NOT NULL,      -- 归属的日历日
    gold INTEGER NOT NULL DEFAULT 0,
    numen INTEGER NOT NULL DEFAULT 0,
    item_gold INTEGER NOT NULL DEFAULT 0,
    items TEXT NOT NULL DEFAULT ''   -- 名字*数量，用 | 分隔
);
-- 索引：(character, day)、(day, source)
```

#### 账本来源（`source` 列）

| 来源 | 内容 |
|---|---|
| `activity_chest:<点数>`、`sign_in`、`sign_in_milestone:<天数>`、`exp_to_numen` | 奖励核心自己的发放 |
| `tower.first_clear:week=<周> floor=<层>` | 通天塔本周首通 |
| `tower.all_time_first:floor=<层>` | 通天塔历史首次到达（元宝是封顶后的实际数） |
| `tower.sweep:week=<周> floor=<层>` | 扫荡补发的首通奖励 |
| `tower.weekly_chest:week=<周> floor=<层>` | 通天塔周结算宝箱 |
| `tower.leaderboard:week=<周> rank=<名次>` | 周排行前十 |
| `<上面的来源种类>.title:<称号>`、`tower.weekly_title:week=<周> <称号>` | 获得称号（没有数量） |
| `mail:<上面的来源>` | 从邮箱领取的奖励（2026-11-30 起通天塔、灵兽谷、御风台的奖励先发到邮箱，领取时记这一行；见 `docs/mailbox.md`） |
| `refine_roll:<装备>` | 洗练一次的消耗：物品列是用掉的洗练石 |
| `refine_keep:<装备>` | 保留洗练结果（没有数量） |
| `beast_valley.clear:difficulty=<难度> grade=<评分>`、`wind_terrace.clear:…` | 灵兽谷 / 御风台通关奖励 |
| `pet_spring_exchange:<兑换项>`、`pet_aptitude:<等级>`、`mount_tier:<阶>` | 灵泉兑换、宠物资质、坐骑升阶的消耗（物品列是用掉的材料，元神为负数） |
| `forge_artifact:<神器>` | 锻造神器的消耗：铜钱、元神是负数，物品列是用掉的碎片 |

账本不存 JSON。（曾经的 Redis 后端已于 2026-12 删除，存储只有 SQLite。）

- 写入走后台快照通道（`storage_snapshot.rs`），失败的行留在队列里下次重试，不阻塞游戏。
- 查询：`db::reward_ledger(存储, 角色, 条数)`（角色为空表示全部，最新的在前）；`db::reward_chest_claimers(存储, 日)` 返回当天领过宝箱的（账号, 角色）。
- 服务器启动时用 `reward_chest_claimers` 恢复当天的账号领取名单，所以重启后"每账号 2 个角色"仍然有效。
- `World::reward_ledger_recent` 保留本进程最近 512 行，方便测试和以后的 GM 命令。

## 协议（`schema/protocol/welfare.fbs`，只追加）

- `AnyC2s` 末尾加 `C2sWelfareRequest { action: Status | ClaimChest | SignIn, tier }`。
- `AnyS2c` 末尾加 `S2cWelfareStatus`：结果和提示、活跃度和来源、5 个宝箱、账号领取人数、签到月份和日期位图、累计奖励、本周元宝和上限、满级转换零头和比例。服务端直接拼帧（和日志页一样），旧客户端把它当未知帧跳过。
- 每个请求都回一整份状态；通过活动大使领奖时也会额外推一份，网页福利页同步更新。
- 桌面端不加新面板，用活动大使对话做同样的事。

## 网页端

- 新增"福利"标签（底部导航第 8 个）。
- WASM 门面（`client/crates/web-facade`）：`welfare_open` / `welfare_claim_chest(tier)` / `welfare_sign_in`，视图 `PlayView.welfare` 是一个只读的扁平对象（并行数组），中文文字在 TS 里拼。
- WASM 体积预算从 1,200,000 调到 1,240,000 字节：原来已经是 1,190,038，只加协议表就多约 12.7 KB，加上解码和投影后是 1,215,472（gzip 400,807，预算 450,000 不变）。

## 测试

- `server/crates/server/src/rewards/tests.rs`：点数累计和封顶、跨日和跨周、宝箱只领一次、账号限制、背包满不改动、元宝周上限、签到一天一次、第 7 天累计奖励、跨月清空、满级转元神、经验丹在上限拒用、账本文本编码、活动大使菜单和文字长度、本周周常和通天塔页（最高层、扫荡选项）、通天塔活跃度每天一次、宝箱和签到里的洗练石。
- `server/crates/server/src/session/welfare_tests.rs`：通过会话处理函数和活动大使对话、从对话领宝箱并写账本、过期节点结束对话、`C2sWelfareRequest` 签到。
- `server/crates/server/src/session/tower_e2e_tests.rs`：端到端——和活动大使对话进入通天塔，普通攻击走真实战斗流程击杀第 1 层首领，世界计时器判定通关，会话发奖，走传送阵进入第 2 层；账本有 `tower.first_clear` 和 `tower.all_time_first` 行，活跃度加了 10 点。另有被拒进入时原因显示为对话文字。
- `server/crates/server/src/reward_grant.rs`：元宝周上限截断和账本行（含称号行）。
- `server/crates/server/src/db/local_sqlite_tests.rs`：账本写入和查询、当天领取名单、从存储版本 1 迁移到 2。
- `server/crates/shared/src/welfare/tests.rs`、`client/crates/wire/src/welfare.rs`、`client/crates/web-facade/src/projection/welfare.rs`：协议往返和投影。
- `web-companion/test/ui_welfare.test.tsx`：福利页请求状态、领宝箱、签到、本周元宝。

## 活动快捷按钮（2026-11-19）

玩家不用再走到活动大使面前：桌面端右上角小地图左边一列 6 个按钮，网页端顶部状态栏下面一行同样的 6 个按钮，点开直接打开活动大使的对应页面。

- 按钮（上到下）：活动（主菜单）、每日（今日日常）、福利（活跃度与福利）、周常（本周周常）、副本（进入通天塔）、日历（活动日历）。悬停提示是对应页面名。中英文都有（锁定条目）。
- 桌面端布局（`client/src/screen_ui/hud/activity_shortcuts/`）：每个 52×18，间距 2，从 y=19（顶栏 18 像素下面）开始，紧贴小地图左边缘：小地图 160×120 时在 x=586..638，6 个按钮正好在小地图高度内（y=19..137）；放大到 320×240 时跟着移到 x=426..478；隐藏小地图时停在组队列表（x=664）左边。按钮框用聊天确认框的按钮图（`chat-message-box-button`，按下用第 2 帧），文字用原版字体，没有新美术。左上角状态图标、顶栏、底栏都不会被挡住。
- 协议：`WelfareAction` 末尾追加 `OpenAmbassador = 6`，`key` 是页面 id（`main`，或主菜单当前的选项 id：`daily`、`afk`、`weekly`、`welfare`、`goals`、`tower`、`trials`、`spirit`、`calendar`）。没有新消息类型。
- 服务端（`rewards::session::open_remote`）：先做和对话时一样的结算（通天塔周结算、日/周滚动、每日任务），生成主菜单，然后把页面 id 当成点了主菜单那一行来校验（和真实点击同一个 `interpret`），所以只能打开当天主菜单里有的页面。未知页面、"离开"、当天没开放的页面回一份 `UnknownKey` 状态；死亡时回 `Unavailable`；都不开对话。新开一次会替换旧的活动大使对话，旧交互号的回应就过期了。
- 远程打开的对话标记 `remote`：之后的回应不检查和 NPC 的距离，其他校验全部照旧。领宝箱、签到、周活跃、赛季、成就、选每日任务、交材料、离线挂机开关、灵泉兑换、资质/升阶都可以远程做；进入通天塔/灵兽谷/御风台本身就会传送玩家，照旧检查死亡、摆摊、已在副本、组队等；扫荡照旧。和 NPC 对话打开的菜单仍然要求在范围内，中文文字和流程没有变化。
- 网页端：`welfare_open_ambassador(page)`，不占用福利页的"请求中"状态；服务端回的对话由现有对话框显示。

测试：`session/ambassador_remote_tests.rs`（远处打开主菜单/福利页、远程领宝箱、页面间跳转、NPC 打开的菜单走远仍结束、未知/离开/未开放页面、死亡、重复打开后旧交互过期）、`shared/src/welfare/tests.rs`（往返和枚举值）、`client/crates/core/src/activity_shortcuts/tests.rs`、`client/crates/core/tests/coverage_contract.rs`、`client/crates/app/src/command/tests.rs`、`client/crates/wire/tests/activity_shortcuts.rs`、`client/src/screen_ui/hud/activity_shortcuts/tests.rs`（三种小地图状态下都在 HUD 内、不压小地图/状态图标/组队列表、点击发出对应事件、英文标签放得下）、`web-facade` `welfare_shortcut_tests.rs`、`web-companion/test/ui_activity.test.tsx`，浏览器端 `server/crates/server/tests/activity_shortcuts_pwright_e2e.rs` + `client/test/activity-shortcuts-pwright.py`（从欧冶子旁边真实点击 活动 和 福利，签到成功，角色没有移动）。

## 后面几批

- 每日任务：第三批的每日委托已由 v2 代替（`docs/design/daily-tasks-v2.md`）。
- 周活跃奖励、赛季、成就、GM 查询和撤销命令、活动日历：第四批（`docs/weekly-season-achievements.md`）。
