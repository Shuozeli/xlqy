# 每日委托与地图三轨策略（XLQY 3.0 改版：已移除离线挂机结算）

> **XLQY 3.0 变更说明**：
> - **离线挂机结算已彻底移除**：`server/crates/server/src/afk/offline.rs` 离线结算与 `托管丹` 已下线，`C2sAfkRequest::SetOffline` 一律由服务端明确拒绝。
> - **三轨地图策略**（全部由 `data/v3/map_policy.json` 配置驱动、支持热更新）：
>   1. **华中手打高爆区**：服务端强制禁止仙侣助手挂机（`AssistantStart` 拒绝），且禁止使用 `免死金牌`，但掉落纯随机高词条极品装备与 `强化宝石`。
>   2. **华东常规区**：允许仙侣助手挂机与生活采集，产出 24h 限时单件附魔与升级所需材料。
>   3. **秘境挂机宝洞**（七星洞二层、花雨洞二层、试炼幻境等）：通过永久 `秘境卷轴` 支付「钱」进入，允许挂机产出魔魄与试炼石。
> - **日常与周常**：提高「钱」产出并引入材料回收任务（`data/v3/dungeons_dailies.json`）。

对应设计 `docs/design/xlqy-3.0-overhaul.md` 与 `docs/design/xlqy-3.0-tasklist.md`。

## 2026-11-23 removed 任务挂机 per user

仙侣助手的「任务挂机」模式（自动走到钟步庭/钟步修接循环任务 → 跨图 → 打怪 → 回去交 → 下一个，也做支线和每日委托）问题太多，按用户决定整体移除。

- **保留**：原版仙侣助手挂机（战斗、采集、拾取、吃药、辅助技能、漫游）、每日委托、活动任务、离线挂机结算、活动大使和活动中心。玩家手动做循环任务（原版的钟步庭/钟步修对话）完全不变。
- **删掉的代码**：状态机 `assistant/quest_mode.rs`、会话适配 `session/assistant_quest/`、白名单 `afk/quest_catalogue.rs`、只为它服务的服务端跨图寻路 `teleport/route.rs`（以及 `afk::scripted_travel_links`、`TaskObjectiveCatalogue::afk_tasks`、`SourceDropCatalogue::task_item_sources`、`TaskIrCatalogue::task_givers`）；客户端的任务挂机按钮、开关和状态行（桌面仙侣助手「任务」页那一行、活动中心标题栏的「日常挂机」开关、日常追踪的「自动」开关、委托卡片的「自动执行」按钮，网页助手的任务挂机卡片）。
- **协议**（只追加，不删不改号）：`afk.fbs` 的 `SetQuestConfig`/`StartQuest`/`StopQuest`、`AfkQuestPhase`、`AfkQuestStop`、`C2sAfkRequest.quest_*` 和 `S2cAfkStatus.quest_*`/`quest_log` 标为 DEPRECATED。服务端仍能解出旧客户端发来的这三个动作，但一律回一整份 `S2cAfkStatus { result: Rejected, message: "任务挂机已移除，请使用仙侣助手挂机" }`，不崩溃、不断线；这些状态字段不再写，旧客户端读到的是"未运行"。`cycle_done_today`/`cycle_max`（手动循环任务今日次数）继续写，活动中心在用。`player_log.fbs` 的 60 `AfkTaskSkipped`、61 `AfkQuestStopped` 不再产生，存档里已有的旧日志照常显示。
- **存档**：`PlayerState.afk` 升到 schema 3，读 schema 1/2 时丢掉 `quest`（任务类别设置）；见下文"存档"。任务挂机的运行状态本来只在内存里（`World.afk.runs`），服务器更新重启后自然没有，任务挂机从不会在登录后自动恢复；它启动的普通助手运行也只在内存里，所以挂机中途更新的角色登录后处于正常的未挂机状态，没有残留的"运行中"标志。

| 系统 | 规则 | 代码 |
|---|---|---|
| 每日委托 | 每个角色每天 3 个，从版本化声明里按飞升阶段抽取；在活动大使处接取；击杀或采集到数自动完成，加 10 点活跃度，发奖并记账本。玩家手动或用普通仙侣助手挂机去打 | 声明 `data/afk/daily_commissions.json`，`server/crates/server/src/afk/{declaration,commissions}.rs` |
| 离线挂机结算 | 下线时记录效率（最近 7 天在线挂机每小时收益的中位数，有绝对上限）；上线时按离线时长 × 70% 发放；每天免费 8 小时，消耗托管时间最多延长到 16 小时 | `server/crates/server/src/afk/offline.rs`，登录结算 `session::afk_requests::settle_on_login` |

### 协议

- `schema/protocol/afk.fbs`（只追加）：`C2sAfkRequest { action: Status | SetOffline, offline_enabled }`（1-3 号动作和 `quest_*` 字段已废弃，见上）；`S2cAfkStatus`（结果、今日手动循环任务次数、今日委托、离线挂机开关、效率、剩余免费时间和可用托管时间、比例、上次结算报告）。每个请求回一整份状态；委托完成、登录结算、活动大使操作后服务端也推一份。服务端直接拼帧，旧客户端当未知帧跳过。
- `player_log.fbs` 的 `PlayerLogKind` 62 `OfflineSettled`（文字由服务端生成；60/61 见上）。

### 界面

- **网页端**：助手页「挂机」子页：今日委托、离线挂机开关、效率、剩余时间和上次结算报告（`web-companion/src/ui/assistant/AfkPage.tsx`；门面 `afk_open` / `afk_set_offline`，视图 `PlayView.afk`）。
- **桌面端**：活动中心（今日委托卡片、循环与离线、离线挂机开关）和活动大使对话。

## 每日委托

- 声明 `data/afk/daily_commissions.json`（`format: xlqy-daily-commissions`，`version: 1`）：按飞升阶段分三档（未飞升、一飞二飞、三飞及以上），每档若干条"在某图击败某怪 N 只"或"在某图采集某节点 N 次"，带权重和奖励（只允许元神、铜钱、物品）。启动时校验：格式和版本、未知字段、档位不重叠、每档至少 3 条、目标必须是该图的固定刷怪（击杀）或采集节点（采集）、奖励物品在目录里。任何一项不对，服务器不启动。
- 每天（服务器本地日历日）第一次需要时抽 3 个不重复的；采集类只有角色有对应采集技能等级时才会抽到。
- 在活动大使"每日委托与挂机"页接取。接取前的击杀不算。
- 击杀（包括组队分享到的击杀、副本里的同名地图）和成功采集计数；到数立刻完成：`rewards::credit_commission` 加 10 点活跃度（最多 30），奖励经 `grant_reward` 发放，账本来源 `daily_commission:<条目>`，日志记"完成了任务「…」"。

## 离线挂机结算

- **开关**：活动大使"每日委托与挂机"页、活动中心，或网页助手的挂机页。存在 `PlayerState.afk.offline.enabled`。
- **效率采样**：在线时每满一分钟，如果仙侣助手在运行（同一次运行），把这一分钟的运行秒数、元神、铜钱增加和助手统计里的获得物品加进当天样本；只保留最近 7 天（`afk.offline.samples`）。
- **记录效率**：正常下线（或离线托管到期）时，如果开了离线挂机，记录下线时间和效率：只看运行满 10 分钟的天，每项取每小时值的中位数；上限：元神 600/小时、铜钱 100,000/小时、每种物品 20 个/小时，最多 8 种物品。离线托管期间角色仍在线，不开始离线挂机。
- **结算**（登录时）：离线时间按服务器本地午夜拆成每天一段，最多算最近 7 天。每天先用免费 8 小时（同一天多次上下线共用），超过的部分消耗托管时间（`manage_time_seconds`，托管丹、离线托管丹、离线托管符增加的时间）最多再算 8 小时。发放 = 效率 × 结算时长 × 70%，物品向下取整，目录里没有的物品不发。经 `grant_reward` 发放，账本来源 `offline_afk:<分钟>m`；日志记"离线挂机结算…"；系统消息显示报告；网页面板和活动大使显示上次报告。
- 原有离线托管（摆摊、队伍）行为不变；托管时间本来就随存档保存，现在离线结算也会消耗它。

## 防刷（§3.7）

- 所有次数按角色计：委托每天 3 个、委托活跃度每天最多 30、离线每天最多 16 小时、一次最多结算 7 天。
- 效率用 7 天中位数并有绝对上限，短时间刷高效率再下线没用。
- 每笔委托奖励和离线收益都写账本。

## 活动任务（2026-11-19）

在活动大使处接的活动会变成任务日志里的正式任务（桌面「任务」窗口、网页「任务」页），分类「活动任务」，有标题、要求（含地点）、描述、目标进度（如 `击败 野狗 0/30`）、相关人物（活动大使）和奖励。

| 种类 | 任务 id | 进度来源 | 完成 |
|---|---|---|---|
| 每日委托 ×3 | `activity:commission/<条目>` | 击杀、采集（同上文每日委托） | 到数自动完成：奖励、账本 `daily_commission:<条目>`、10 点活跃度 |
| 每日通天塔 | `activity:daily/tower` | 真实通关一层（扫荡不算） | 自动完成，账本 `activity_task:daily/tower@<日>` |
| 每日灵兽谷 / 每日御风台 | `activity:daily/beast_valley`、`activity:daily/wind_terrace` | 一次领奖的灵兽谷 / 御风台 | 自动完成，账本 `activity_task:<id>@<日>` |
| 本周活跃目标 | `activity:weekly/active` | 本周活跃（每日活跃度累计，接取时已有的也算） | 每分钟检查，达到即完成，账本 `activity_task:weekly/active@<周一>` |

- **声明**：`data/afk/activity_tasks.json`（`format: xlqy-activity-tasks`，`version: 1`；`afk/declaration.rs` 校验：格式版本、未知字段、id 形如 `daily/<名>` / `weekly/<名>`、事件不重复且与周期一致、次数范围、奖励只允许元神/铜钱/物品且物品在目录里）。任何一项不对，服务器不启动。
- **接取**：活动大使「今日日常」页每个还没接的活动一行「接取：…」（`ambassador/daily`，选项 `activity:<key>`）；接取后回一行说明，并立即推送任务快照。「每日委托与挂机」页的「接取今日委托」一次接三个，同样进任务日志。系统未开放（没有通天塔/灵兽谷声明）时不列出也不能接。
- **放弃**：任务日志里选中活动任务按「重置」（桌面）发 `C2sTaskCommand { Reset | Abandon, task_id, expected_revision }`；委托回到未接、进度清零，声明的目标删除，可再接。已完成的不能放弃；过期的 revision 拒绝。
- **重置**：每天第一次分钟检查（或下次见活动大使）清掉昨天的委托和每日目标；每周一清掉上周的周目标。
- **协议**（只追加）：`TaskLifecycleRecord` 末尾加 `activity: bool`、`activity_map: string`。活动任务不写 `TaskState`，由 `afk::activity::snapshot_rows` 投影到 `S2cTaskSnapshot`；每次变化推进 `transition_seq`，所以命令结束时会话照常发新快照。客户端 `decode/task_log.rs` 对 `activity` 行不要求 `任务记录` 条目。
- **英文**：标题、要求、描述、奖励是 `tr!` 模板（`data/i18n/en/server.messages.json` 锁定条目），英文会话在出站时翻译，地图/怪物名用词表。

## 存档：`PlayerState.afk`（schema 3）

字段缺失（旧存档）时用默认值。读档迁移（`AfkState::migrate`，迁移后存档标记为已改、下次保存写 schema 3）：

- schema 1 → 3：没有声明的目标；已接的委托原样成为活动任务，revision 为 0；丢掉 `quest`。
- schema 2 → 3（2026-11-23）：丢掉已移除的任务挂机类别设置 `quest`（`cycle` / `side` / `commissions`），其余原样保留。`quest` 仍按原格式严格解析，格式不对照样读档失败。

fail closed：`schema_version` 不是 1、2 或 3；schema 3 的记录里还有 `quest`；未知字段；委托或活动任务进度越界、样本未排序或越界、待结算却没有效率等，都会让读档失败。

| 字段 | 含义 |
|---|---|
| `commission_day` / `commissions` | 委托所属日、今天的委托（条目、种类、目标、地图、需要数、进度、已接、已完成、任务日志 revision） |
| `activities` | 已接的声明活动任务（id、所属日或周一、需要数、进度、已完成、revision），最多 16 个 |
| `offline.enabled` | 离线挂机开关 |
| `offline.samples` | 最近 7 天的在线挂机样本 |
| `offline.since_unix_ms` / `offline.rate` | 待结算的下线时间和当时的效率 |
| `offline.used_day` / `used_free_secs` / `used_extra_secs` | 当天已结算的免费、托管时长 |
| `offline.last_report` | 上次结算报告 |

## 测试

- 存档迁移：`server/crates/server/src/db/afk_tests.rs`（schema 2 带 `quest` 的存档读入后丢掉 `quest`、其余不变、再保存不写 `quest`；schema 3 带 `quest` 失败；`quest` 格式不对失败；schema 1 迁移；未知版本失败）、`shared/src/afk/tests.rs`。
- 真实会话：`server/crates/server/src/session/afk_requests_tests.rs`（状态请求回整份状态并抽取今日委托；旧客户端的三个任务挂机动作回 `Rejected` 且不启动任何东西；废弃动作仍能从线上解码；登录结算发奖、记账本、发报告；骑乘跑进传送陷阱后落地站立、能下坐骑）；`session/welfare_tests.rs`（活动大使菜单接取委托、开启离线挂机）。
- 委托和离线：`afk/tests.rs`（声明校验、抽取、接取前不计、地图、完成发奖/账本/活跃度、副本地图、效率中位数和上限、样本累计、跟踪器、结算 70%、托管延长到 16 小时、同日共享额度、多日、未知物品、按午夜拆分、下线记录）。
- 协议和界面：`client/crates/wire/src/afk/tests.rs`（旧服务端填了废弃字段也能解；请求不写废弃字段）、`web-facade` 投影和 `game/tests/afk_tests.rs`、`web-companion/test/ui_afk.test.tsx`（没有任务挂机控件）、活动中心 `screen_ui/activity_hub/dsl_tests.rs`。
