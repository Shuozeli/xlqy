# 原版仙侣助手共享 `m_AttackCount`：真实 Chrome E2E 设计

状态：当前严格候选 release 二进制 `f7d994ab...` 的 g3 真 Chrome 整链已通过 10/10；
旧 r6 对旧二进制的失败证据保留，不回写或冒充成功。
判定器在 `assistant-shared-counter-e2e-contract.py`，AAA 在
`test_assistant_shared_counter_e2e_contract.py`。

## 为什么不能把“近处刷一只怪”当作这个测试

原版 `GameClient/Src/Assistant.cpp` SHA-256 为
`5624959b24b3c3356a173c1668b4fa8db0fceae58b5150f779278e7cd10502c5`。
`AutoGet:1520–1594` 缓存 `m_GetNpc`，用**同一个** `m_AttackCount` 记采集 `DoRun` 失败与采集动作；
`AutoAttack:526–602` 取得新怪时将该计数归零，再为失败 `DoRun` 和成功发出的攻击加一。
在 `OnNormal:480–520` 中，资源的自动反击 `GetAttackNpc` 只有当怪物的目标确实是本人时才进入。
`AutoGet` 的反击分支无论 `AutoUseSkill` 是否发出命令都 `return false`，故 `OnNormal`
同一个回调仍可继续到后面的 `AutoAttack`；当 F1 此刻为空时，该分支取得新怪并归零计数。
Rust 对应分支在
`server/crates/server/src/assistant.rs:885–965`。

现有 `/debug/simulation/combat/showcase` 强制新怪 `active_ai=false`
（`server/crates/server/src/world.rs:4690–4728`），而且没有让它锁定本人的参数。
因此只把怪刷得比药草更近会走普通资源让路，**释放缓存采集目标**；它无法检验这次修复。

## 无服务端改动的优先方案：正常攻击种仇恨

在助手启动前，用现有 combat-showcase 刷一只来源 `玄灵兽`，保持 F1 空白，角色用
`window.xlqy_cmd('attacknow <actor-id>')` 发送普通 `attack` 意图；服务端仍独立验证目标、位置、
存活和伤害。普通命中后 `server/crates/server/src/combat.rs:1509–1523` 会调用
`NpcInstance::select_player_target_after_attack`；空目标时
`server/crates/shared/src/models.rs:3395–3401` 明确设置 `target_player`、`target_kind=Player`、
`active_ai=true`。不得把已击杀、未被服务器接受，或只有客户端动画的攻击算作成功。

现有 `/debug/simulation/combat/relocate` 仅改同一演员的坐标、归家点、状态与路线，保留
ID/HP/仇恨并广播 `NpcChanged`（`world.rs:4754–4790`）。把它移至来源椭圆距离比药草远、
但距离本人严格小于 X=400、Y=200 的可通行点；`world.rs:947–996` 在任一边界达到
400/200 时清除仇恨。由于普通 AI 会追击，每次推进来源回调前后都须核对怪仍比药草远、
采集 lease 仍为旧 ID、主角仍未移动；必要时在暂停时钟时再次 relocate。四次药草
`DoRun` 拒绝后，再将**同一 ID** 的怪放回足够近的位置，等待它对本人的权威命中事件，
才允许执行反击回调。客户端 `NpcView` 不公开仇恨字段，光看展示或 `204` 都不算证明。

战斗完成后，现有 combat-showcase `reset=true` 只能替换敌人，不能传 `count=0`。
用一个**不同名字、不匹配本次打怪过滤器**的新怪在视野外进行 `count=1,reset=true`，
从而移除旧 `玄灵兽` 并保留 `TaskObject` 药草的实体 ID。需要验证已看到旧怪的真实
`NpcDespawned` 收敛，且资源仍保持原 ID、位置和贴图。新怪的源地图坐标必须在地图内且
来源可通行，不能写死一个未经验证的远点。

若隔离 Chrome 实测发现正常攻击不能稳定得到非致命仇恨、怪在四次采集前闯入，或替换路由
不能在保留药草的同时完成退出，则先保留 `browser_e2e=false`，再考虑最小 debug-only
「让已存在来源怪攻击指定在线玩家」夹具。夹具须校验在线玩家、同地图、怪来源身份与距离，
不得触及生产路由或普通地图。即便新增夹具，浏览器仍须看到怪对本人的**权威命中**。

## 同一次运行的 Arrange / Act / Assert

1. 独立服务二进制与前端 URL 绑定同一个 debug-simulation 后端，服务日志写入本次任务专用文件。
   `tools/e2e/headless-chrome.sh start/status` 后，在新的 Pwright 工作目录以 loopback CDP 打开该页面；
   绝不使用 Codex 内置浏览器或正常 Chrome profile。新注册道家角色，检查主角、地图、宠物、
   NPC/资源所有贴图完全 loaded 且 0 failed。记录服务二进制 SHA、原版 SHA、客户端 bundle SHA、
   角色 ID、助手 run ID 与各日志文件偏移；不重启同一次助手运行。
2. 在启动助手**之前**用正常 `walk` 移动，在来源格中心行走后以第二次正常 `walk` 中断
   source Run，让服务端确认位置与格中心向东偏 17–27 单位。`乾坤符` 的来源投射物第一帧从
   32 单位开始、命中矩形半宽 16；偏移过小会出现合法的近身投射物盲区。
   当前源障碍图附近的可选例子为玩家 `(10102,11376)`、格中心
   `(10080,11376)`、阻挡格中心 `(10208,11376)`：药草与人相隔至少 100 source units，
   `FindPath` 的目标回退只能得到紧邻当前格的一步路线，因此返回不可达。
   具体坐标应由当前浏览器主角坐标和 `data/maps/obstacles/catalogue.json` 的来源格网重新求出并检查，
   不能把这个例子硬编码为所有账号的起点。
3. 暂停隔离服务与客户端时钟；以现有资源 showcase 在阻挡格放一株来源 `并蒂莲`，
   `mode=gather,index=0,at_origin=true,full=false`。刷一只来源 `玄灵兽`，以范围内的
   普通 `attacknow` 取得**非致命的服务器权威命中**，记录主角 action history 中普通攻击
   `result_code=3`、怪物 HP 前后严格下降但仍大于零；再 relocate 到符合上述仇恨边界、
   且比药草远的可通行位置。普通助手 UI 只开启“采集”和“打怪”，
   分别设置精确名称过滤，其余活动、药品、打坐、逃跑、坐骑、聊天、组队、礼包、修理、鉴定、效率
   和所有辅助技能关闭。攻击栏仅开 F1，间隔在原版 UI 允许的选项内设 1 秒，
   但主角快捷栏 F1 暂不绑定技能。1 秒让空快捷栏在 fallback 消耗的槽位计时器于下一回调重获资格，
   避免额外怪物 `DoRun` 污染共享计数。保存后读取权威
   `saved_*` 投影逐项核对。
4. 启动助手，仅通过受控时钟逐个推进来源主循环。每拍前按需要重置同一怪的远位置；
   渲染快照必须显示它仍存活且贴图已加载、来源椭圆距离大于 100 且不小于药草距离，
   同时 X/Y 严格小于仇恨丢失边界 400/200。服务端 `assistant navigation plan rejected`
   warning 必须有该角色、该药草 ID、唯一递增 navigation ID 与
   `navigation-unreachable`；连续**四次**拒绝后缓存目标仍是同一株药草，主角不移动，
   资源仍存活。通过助手统计页的 Refresh 读取服务器 `running_ms` 与 `gather_attempts=0`，
   而不把浏览器本地秒表当成权威回调。
5. 用现有 relocate 将**原来那只** `玄灵兽` 放到主角同一来源格、但不同世界坐标；
   记录来源格号 `x//64,y//32` 与主角一致，而来源椭圆距离大于零且不超过 100。
   等待怪物在本阶段实际命中主角，此时 F1 未绑定。
   下一次来源回调的 `AutoUseSkill` 必须不可用，`AutoAttack` 取得怪目标并归零共享计数。
   对同格怪的第一次 `DoRun` 应产生对应怪 ID 的服务端寻路拒绝，主角仍不移动。
   然后在**同一个助手 run ID** 用正常 `AssignQuick`（不是 DebugSkillFixture）把已经学会的
   `道家/符术/001` 绑到 F1：`SkillCommandKind::AssignQuick` 不属于
   `is_manual_override_command`，不会人为重启挂机。下一回调必须有恰好一次主角对该怪
   `UseSkill` 的权威 Accepted → Hit；宠物伤害不算主角的 `m_AttackCount`。
6. 以 `count=1,reset=true`、不同名字的新 combat-showcase 怪替换这只怪，
   **保留原资源实体与 ID**；不能重新调用资源 showcase 来制造一株看似相同的药草。
   反击施法的同回调 `AutoAttack` 还必须对原怪发出第二次、独立的活 `DoRun`，同格拒绝记为
   `navigation_id=6`。共享计数此时为 2（两次怪寻路失败），因此同一株药草还可有
   **三次**权威寻路拒绝（`7–9`），每次之后仍被缓存；下一来源回调才触发采集上限 5，
   不发出第 10 次拒绝，客户端只忽略该资源，不删除共享世界节点。旧的分离资源计数会沿用战前 4，
   第一次续采后即达到 5，无法通过第三次续采门禁。
7. 每一步保存有界的浏览器渲染投影、action history、transport history、服务器日志切片与本次时间戳。
   所有阶段要求地图背景、主角、宠物和新入场演员贴图稳定加载、0 failed，action/transport 无 gap，
   统计时间单调，run ID 恒定；最后才调用证据判定器。失败时保存原始诊断，不把夹具失败称为游戏失败。

现有判定器故意要求“战前四次资源拒绝 → 怪物权威命中与第一次怪拒绝 →
反击回调第二次怪拒绝及一次主角技能 → 战后三次资源拒绝 →
下一拍无第十次拒绝且目标被局部放弃”。它同时拒绝换 run ID、贴图未加载、无真实怪打人、
没有主角技能、资源身份/位置被换、提前放弃，以及多计一次拒绝；仅在整链通过时置
`browser_e2e=true`。

## 2026-10-10 实跑与失败边界

- 首次尝试在沙盒内启动独立 Chrome 被 macOS `launchctl` 权限拒绝；改用已授权的本机独立
  CDP 进程，未借用内置浏览器。
- 第二次报告 `.../.artifacts/assistant-shared-counter-e2e-20261010b/report.json`：正常
  `walk` 收敛在来源格中心，而夹具要求中心+8；助手尚未启动，不能当游戏失败。
- 第三次报告 `.../.artifacts/assistant-shared-counter-e2e-20261010c/report.json`：普通
  Run 中途正常 Stand 已得到同格非中心位置，并取得普通攻击的权威非致死 Hit；测试在助手
  活动数组下标与来源 UI 活动 code 不同处 fail-closed，助手尚未启动。
- 第四次报告 `.../.artifacts/assistant-shared-counter-e2e-20261010d/report.json`：同一次
  run 获得药草 `navigation_id=1..4`、怪物 fallback `navigation_id=5`、怪物对玩家权威
  `Accepted→Hit`，F1 赋值也由服务器确认。但玩家与怪只差 11 单位，所选来源 `乾坤符`
  是 move-code 10、speed 16 的投射物，首帧从施法者前方 32 单位采样，矩形半宽 16；
  因此多次技能 `Accepted` 而没有 `Hit` 是夹具落入来源盲区。默认技能槽间隔 3 秒又使
  此后出现多次怪物 `DoRun` 拒绝，已主动中止；**没有续采证据、不能宣称 E2E 通过**。
  新版夹具改为同格向东偏移 17–27，并从来源技能 UI 设 1 秒间隔；额外怪物拒绝会立即失败。
- r5 报告 `.../.artifacts/assistant-shared-counter-e2e-20261010e/report.json`：来源 UI 的
  1 秒槽和中心+20 几何均成立，但夹具在怪物 `navigation_id=5` 后一次跳过 1 秒，
  怪物晚到的权威 Hit 与下一来源回调混在一起，出现 `navigation_id=6` 怪物拒绝。
  这轮在 F1 赋值前 fail-closed，不能据此断言产品计数。
- r6 报告 `.../.artifacts/assistant-shared-counter-e2e-20261010f/report.json`，不可变隔离
  release SHA-256 `60f659f397fa63290f7d0975a367a1d4d2b3edd957c71b8c729231101314f1a3`：
  原药草权威拒绝 `navigation_id=1..4`；同 ID 怪的唯一 fallback 拒绝为 `5`，
  于模拟时钟 `14.7999 s` / 助手 `running_ms=5000`；此后每 `+100 ms` 的统计均仍为
  `5000`，怪物→主角权威 `Hit` 序号 `6` 于 `15.5999 s` 到达，F1 同时绑定，
  严格早于下一来源回调 `15.7999 s`。主角 `道家/符术/001` 对该怪
  `Accepted` 序号 `8`、`Hit` 序号 `9`；同 run ID `6` 的药草在 `running_ms=7000/8000/9000`
  对应 `navigation_id=6/7/8`，然而 `running_ms=10000` 又发出第 4 次续采拒绝
  `navigation_id=9`。报告 `status=failed`、`browser_e2e=false` 是真实合同失败；测试 finally
  已关闭专用标签页并恢复隔离模拟时钟，公服未碰。

## r6 来源调用链与待修点

原版 `Assistant.cpp:1552–1559`：缓存药草遇到正在打主角的怪时，先 `DoStand()`，
`AutoUseSkill(Npc2)`，随后**无条件 `return false`**。因此 `OnNormal:510–520` 在同一回调
继续执行 `AutoSkill`（本夹具全部禁用）与 `AutoAttack`。此时怪目标仍是上一步取得的
`m_AttNpc`，所以不会再把 `m_AttackCount` 归零。`AutoUseSkill:1285–1311` 在发出
第一道技能命令时把 F1 槽计时器归零；同回调 `AutoAttack:582–596` 再试技能时槽位
尚未到 1 秒，于是对同格、不可达的怪 `DoRun`，若未进入 `NPC_RUN` 则计数加一。
`KmSpc.cpp:195–340` 的 `UseSkill` 只排队 `DoCommand(NPC_MAGIC,...)`；
`KmNpc.cpp:242–286` 的 `DoRun` 只有 `FindPath` 成功才转 `NPC_RUN`，故来源几何使这次
补充计数与技能命中可以并存。即来源预期：nav5 后计数 1，反击施法同回调的失败追怪
使计数 2，第二次追怪为 nav6，续采 nav7–9 后达上限 5，下一拍不再 nav10。

在 r6 使用的旧 Rust 二进制中，`server/crates/server/src/assistant.rs:930–934` 在资源反击技能
`begin_resource_counterattack_skill(...)` 后直接 `return prelude`；
`assistant/skill_selection.rs:118–126` 没有共享计数更新；相反，正常 `drive_combat`
在 `assistant/combat_driver.rs:200–205` 会对发出的攻击计数。这让 r6 的反击路径
少一次同回调 `AutoAttack` 的失败 `DoRun`，与权威 nav9 完全吻合。服务端修复须保留
原版的条件性行为，并添加“缓存药草 → nav5 怪拒绝 → 有效反击技能 → 同回调失败追怪
→ nav6 第二次追怪 → nav7–9 续采 → 无 nav10”的 AAA；不能为了过浏览器测试直接降低采集上限或修改
判定器。修复后用全新账号/目录重跑本 runner，并重新审查独立服务端回归。

所有浏览器轮次使用新账号和独立 Pwright 状态目录，失败报告不覆盖；当前实跑所用旧
`a394d749` 二进制及日志另存。以下 g3 是修复后的新证据，不修改 r6 报告。

## 2026-10-10 g3：当前 release 二进制通过

- g1 在注册前被精确 WebSocket Origin 的 403 拒绝，属于隔离服务启动配置错误；
  g2 按正确配置重跑，在已修代码的第二次 `DoRun`（怪物 `navigation_id=6`）被旧判定器
  “技能命中前不得有怪物重试”拦住。两份失败报告均保留，不作为产品回归。
- 判定器改为要求第 6 次在反击回调 `running_ms=6000` 对同一怪真实拒绝；
  仍禁止额外怪物拒绝，并要求同 run 的技能 Accepted→Hit、药草 `7–9`，下一拍无 `10`。
  离线判定器与几何 AAA 26/26 通过。
- g3 使用全新账号、Pwright 工作目录、（当时的）独立 Redis 命名空间和可审计服务日志；
  `.artifacts/assistant-shared-counter-e2e-20261010g3/evidence/report.json` SHA-256
  `f965ea217dee45ce3bf77d046c0cd0b760b6106ae55e447ecda25dc4cc3c718c`。
  来源 `Assistant.cpp` SHA-256 `5624959b...`、服务器 `f7d994ab...`；10/10 门禁通过，
  `browser_e2e=true`。药草 `1–4`、怪物 `5–6`、药草 `7–9`；
  反击第六次在 `running_ms=6000`，技能目标有权威 Accepted→Hit，
  `run_id=1` 不变，未出现第 10 次，原药草世界实体仍在。此结果证明 AutoGet/AutoAttack
  的本场景共享计数链，不自动证明 AutoDig/AutoPeel 的同一反击场景。
