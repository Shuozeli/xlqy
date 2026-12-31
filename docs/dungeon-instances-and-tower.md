# 副本实例与通天塔

对应设计：`docs/design/afk-quest-reward-design.md` 第 6.2、7.1、7.2、7.3 节，决定 8–11、13。

## 1. 副本实例（地图实例）

- **实例键**：`World.maps` 里公共地图仍以原地图名为键；副本地图的键是 `<底图>@<种类>:<编号>`，例如 `小比武场@tower:7`。工具函数在 `server/crates/shared/src/map_key.rs`（`base_map_name`、`is_instance_key`、`instance_key`）。原版地图名里没有 `@`。
- **底图**：`MapInstance.base_map` 记录底图名。地形和阻挡（`PassabilityMap` 的所有查询）按底图解析，所以同一张小比武场可以同时开多份。
- **客户端不改**：所有发给客户端的地图名都在出口处去掉实例后缀——`encode_s2c`（EnterMap、MapPkMode、NpcVisibility、MoveAck、EntityMovement、ActorMotionPlan/Stopped、ActionResult、SkillPresentation、MapPresentation、TeamUpdate 查看、FriendList、FriendProfile、角色列表、ActorRunReaffirmed）、世界快照 `snapshot.rs`、玩家日志的地点（`PlayerLogEntry::kill/died`）。按值转换消息的地方可用 `strip_instance_keys`。0.4.0/0.5.0 桌面客户端和网页端照常加载小比武场。
- **陷阱与传送标记**：底图 `.map` 陷阱脚本（`client_trap_script_at`）和 EnterMap 的传送标记按实例键查，所以副本里没有出口陷阱和传送点；助手攻击视线检查按底图（含陷阱）计算。
- **服务端查找**：玩家的 `PlayerState.map` 就是实例键，所以按地图找 NPC、广播、可见性、当前频道聊天、助手目标、战斗、拾取等都自动只作用于本实例。按地图名索引的静态数据（传送点、商店、地图 NPC 脚本 `talk/<地图>/<NPC>`、原版脚本 `AddMapNpc("小比武场",…)`、`SetMapPk`）用的是原地图名，只作用于公共地图，不会进副本。
- **PK 模式**：实例 PK 模式为 2，原版所有召唤/传送到玩家的脚本都拒绝 ≥2 的地图，所以别人无法被拉进或传进副本。
- **归属**：一个玩家或一支队伍（`InstanceOwner::Player/Party`）。只有归属者能进入（`may_enter_map`）；队伍变动后不再属于该队伍的人会被送回杭州城。
- **生命周期**：空置 60 秒回收；挑战失败（超时）后空置立即回收；服务器重启时全部作废。
- **存档**：存档里永远不会出现实例键。`db::encode_player`/`decode_player` 和断线存档 `player_for_disconnect_save` 会把副本里的角色存到杭州城活动大使旁边（默认 `杭州城 (10139, 10265)`，运行时取最近的可走点）。重连时 `restore_player_location` 同样处理。

## 2. 通天塔

- **声明文件**：`data/dungeons/tower.json`（`format: "xlqy-tower"`、`version: 2`）。启动时按 `TowerCatalogue::load` 严格校验：未知版本、未知字段、怪物模板不存在或不是战斗怪、道具不在道具表、层号不连续、守关标记与 `gatekeeper_every` 不一致、小怪数量不在 4–8 之间，都直接拒绝启动。
- **地图**：每层都用小比武场（决定 8）。
- **怪物**：原版怪物模板，只借外形、招式和物理/法术/元素的偏向；等级、生命、攻击、防御、命中、闪避由 `strength` 按楼层给出：声明几层，中间按等比补齐。首领是普通怪的 `boss` 倍，守关再乘 `gatekeeper_life_pct`。元素攻击总和是攻击的 `element_attack_pct`，因为护甲挡不住它。每 10 层一个守关大 boss（第 10 层九幽魔君、第 20 层幽冥鬼王、第 30 层赤角仙）。塔里的怪不刷新、不给原版经验和掉落、不跑原版死亡脚本——奖励只在首通和扫荡时给（7.2）。
- **换用的怪物（2026-11-23）**：原版 NpcList 里的 牛头武士、羊头武士（L60、类别 1）和 玄冥妖王（L69、类别 3）的 CHR（`/Char/任务/关卡/牛头武士.chr` 等）不在任何原版 `.big` 包里，原版客户端也画不出来，塔里会出现没有贴图的怪。原版没有通天塔数据可参照，所以按等级、类别和属性就近换成有原版美术的怪：第 5 层小怪 牛头武士 → 金甲牛头怪（L58、类别 2，生命/攻击/防御 20250/3825/13995，原 17895/3293/12038）；第 6 层小怪 羊头武士 → 青面羊魔（L65、类别 1，12353/2129/7785）；第 15 层 boss 玄冥妖王 → 烈鬼巨象（L66、类别 3，65000/14400/52650，原 100000/12000/54900，和第 13、14 层 boss 同为 65000 生命）。2026-12-25 起属性只看楼层，这些数字不再起作用。服务端测试 `every_renderable_npc_template_has_a_visual_descriptor` / `every_tower_spawn_has_a_visual_descriptor` 保证塔里每个怪都有贴图。
- **组队**：单人或 2–5 人（决定 9）。boss 生命每多一人 +50%。队长开启，队长同地图的在线队员一起传入；之后队员也可以自己进入同一实例。
- **流程**：进入 → 本层限时 600 秒 → 击败 boss 后出现「通天塔传送阵」→ 与传送阵对话，同一实例换成下一层的怪；第 30 层通关后传送阵改为离开。死亡、超时、主动离开都回到杭州城活动大使旁（死亡时顺带复活）。
- **过关特效与邮箱（2026-11-30）**：每层通关放烟花和横幅（第 30 层放大烟花，`docs/stage-clear-fireworks.md`）；首通、扫荡、周结算的奖励发到邮箱领取（`docs/mailbox.md`）。
- **周进度**：每周一 00:00（服务器本地时间）重置（决定 11）。下次进入从「本周最高层 + 1」开始。
- **存档**：`PlayerState.tower`（`shared/src/tower.rs`，`schema_version: 1`，读写时校验，不认识的版本拒绝）：本周记录（最高层、累计用时、到达时间）、最近 4 周历史、已结算周、历史最高层、称号、周称号、当天扫荡数。

### 奖励（7.3）

全部通过 `reward_grant::grant_reward(player, items, source, rewards)` 发放：每笔都写进奖励账本（来源 `tower.first_clear`、`tower.all_time_first`、`tower.sweep`、`tower.weekly_chest`、`tower.leaderboard`，称号另写 `<来源>.title:<称号>` 和 `tower.weekly_title:…`，见 `docs/rewards-core.md`）。元宝和奖励核心共用每个角色每周 500 的上限，超出部分不发，账本和系统消息都写实际发放数。数值都在 `tower.json` 里，可直接调整。

| 时机 | 内容 |
|---|---|
| 每层本周首通 | 元神 40×层（2026-12-27 前是 100×层）、铜钱 20000×层 |
| 每 5 层本周首通 | 另加强化宝石 ×(层 ÷ 5)；第 5/15/25 层另加洗练石 ×1 |
| 第 10 / 20 / 30 层本周首通 | 无瑕升级宝石 ×2 + 神器碎片 ×5 / 完美升级宝石 ×2 + 神器碎片 ×10 / 完美升级宝石 ×3 + 70级神器碎片 ×10（固定数量，无随机）；守关层另加洗练石 ×3 |
| 历史首次到达某层（终身一次） | 元宝 2×层；第 10/20/30 层另给称号「通天塔·十层/二十层/三十层」 |
| 周结算（按上周最高层） | 7 档宝箱（1、5、10、15、20、25、30 层）；5 层起另加洗练石 ×(层 ÷ 5)，即 1/2/3/4/5/6 个 |
| 周排行（最高层 → 累计用时 → 名字） | 前 50 名：钱、天兽令、强化宝石；前 10 名另给 7 天称号（通天剑圣 / 凌霄尊者 / 摘星问道）。数值在 `data/v3/dungeons_dailies.json` 的 `sky_tower.weekly_ranking` |

- 首通判断：本周首通 = 层数 > 本周最高层；终身首达 = 层数 > 历史最高层。重打同一层没有奖励。
- **周结算**：一周从周一 00:00 到周日 24:00（服务器时间）。在线角色在周日 24:00 后的一分钟内结算，不在线的角色上线后一分钟内结算（`instance::refresh_tower_progress`，每分钟一次，接触通天塔时也会做）：上周移入历史，宝箱和排行奖励发到邮箱。称号从该周结束时起算 7 天，过期才上线就不再给。
- **排行只有一份**，在内存里（`V3RuntimeService::tower_board`），每次通关或扫荡时由角色自己的本周进度更新，随存档写入 `v3_tower_ranking`，开服时读回。结算和排行页都直接用它，不读存储。
- **扫荡**：可扫到「上周最高层 − 5」，每天最多 10 层；每扫一层发该层的本周首通奖励（含洗练石），排行用时按该层限时（600 秒）计。
- **活跃度**：每天真正打通至少一层（不含扫荡）给 10 点活跃度（`rewards::credit_tower_clear`）。

一周爬满 30 层能拿到的洗练石：首通 3×1 + 3×3 = 12 个，周结算宝箱再给 6 个。

## 3. 入口

- 杭州城活动大使：主菜单「进入通天塔」打开通天塔页（本周最高层、历史最高层、下次从第几层开始、扫荡范围），选项「进入通天塔（第 N 层）」、可扫荡时「一键扫荡（至第 M 层）」、返回；「本周周常」页同样显示本周最高层和扫荡状态并提供这两个选项。会话里由 `session::instance::ambassador_tower_action` 调用 `enter_tower` / `sweep_tower`：进入成功就关闭对话并传送；被拒的原因（摆摊、死亡、只有队长能开启、已在副本、暂未开放……）和扫荡结果作为对话文字显示。和活动大使对话前先调用 `refresh_tower_progress` 做周结算。其他入口：`leave_tower`、`tower_top_ten`。
- 临时 GM/测试入口：聊天输入 `/通天塔 进入|离开|扫荡|进度|排行`（仅 `--debug-simulation` 服务器或 GM 账号可用）。
- 排行也可以用 `TopTenRequest` 类别 6 读取（客户端暂未显示）。

## 4. 仙侣助手

助手的目标列表来自玩家当前地图键，所以在塔里只会打本实例的怪；寻路和阻挡按底图。「通关后自动进下一层」留了 `TODO(assistant-auto-advance)`。

## 5. 代码位置

- `server/crates/shared/src/map_key.rs`：实例键与出口去后缀。
- `server/crates/shared/src/tower.rs`：存档结构。
- `server/crates/server/src/dungeon.rs`：实例注册表、通天塔声明校验、刷怪、每秒检查（清层、超时、死亡、回收）、周进度与排行的纯函数。测试在 `dungeon_tests.rs`。
- `server/crates/server/src/session/instance.rs`：会话侧（传送、发奖、GM 指令、传送阵对话）。
- `server/crates/server/src/reward_grant.rs`：统一发奖入口。
