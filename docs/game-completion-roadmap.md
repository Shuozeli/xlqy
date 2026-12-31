# XLQY 游戏完成路线图

状态日期：2026-08-20

这是当前产品实现的统一任务清单。它负责回答“下一步做什么、完成标准是什么”。
细粒度特性与测试覆盖现由
[`client-features.md`](client-features.md) 与 [`declarative-semantic-test-system.md`](declarative-semantic-test-system.md) 跟踪；协议和数据边界由
[`runtime-json-cutover.md`](runtime-json-cutover.md) 跟踪。

## 当前产品决策

1. 当前主线是完成游戏机制，不继续扩张基础设施迁移。
2. 继续使用 Rust、Bevy 和 WASM 客户端；Lightyear 方案不进入生产主线。
3. 结构化网络消息继续使用 FlatBuffers，WebSocket 只接受和发送 binary frame。
4. 配置、声明和持久化数据允许使用 JSON。JSON 是存储/编辑格式，不是生产网络格式。
5. 任何进入运行时的 JSON 都必须先通过版本和 schema validation，再转换成 typed Rust
   model。需要下发给客户端时，再由 typed model 编码成 FlatBuffers。
6. 不允许把 JSON 文件、JSON HTTP response、WebSocket text frame 或 JSON fallback 暴露给
   游戏客户端。
7. 截图和 GIF 是人工审阅证据；测试通过条件来自 typed state、事件、时间和渲染语义。

## 已建立的基线

- Rust/Bevy/WASM 客户端能够加载 typed 地图、地形、建筑、玩家、NPC、怪物和 UI。
- 地图、路径、物品目录、技能目录和 gameplay WebSocket 已使用 FlatBuffers serving。
- 客户端不再使用旧 Canvas/JSON gameplay fallback。
- Server 内存是在线权威状态；存储通过 nonblocking snapshot 接收可恢复副本。存储在 2026-08 时是
  Redis；2026-11-16 起线上和桌面版都用一个本地 SQLite 文件，2026-12 删除了 Redis 后端。
- 登录/重连只发送 initial/resync world baseline；每秒只发不含玩法域的 heartbeat。
- 34 个声明式场景全部通过，产生 534 张可审阅截图。
- 166 个玩家技能都有 typed trace 和动画证据；当前合并结果 166/166。
- 角色加点、200 格背包分页、跨页移动、排序、装备和卸装已有真实 UI/E2E 证据。
- 新手任务接取、三类目标展示和 onboarding 重连已有 typed E2E 证据。
- 173 个高优先级 BOSS 候选素材已有组合映射证据；25 个进入当前场景聚合。

## P0-A：任务完整玩法闭环

当前测试主要证明“可以接取、可以显示目标”，尚未证明任务能够被真正完成。

- [ ] 实现并测试 `花蝴蝶 0/20 → 部分进度 → 20/20`。
- [ ] 测试固定怪任务掉落门禁：未接任务不掉，接取后掉，完成后停止掉落。
- [ ] 测试普通常驻怪兼任任务目标，证明接任务不会复制或替换种群。
- [ ] 测试脚本临时任务怪：触发前不存在，触发后生成，死亡后按原版规则删除/复活。
- [ ] 完成任务交付的正式 NPC 对话链路。
- [ ] 断言任务完成后的 EXP、金钱、物品和任务状态。
- [ ] 定义并测试背包已满时的任务奖励策略。
- [ ] 修复并钉住 `朱妮被劫` legacy catalogue 与 task IR 的数据冲突。
- [ ] 增加完整主线任务的断线重连和存储 recovery：步骤、变量、击杀、背包、奖励一致。
- [ ] 增加放弃、重新接取、失败、计时和分支/前置任务场景。

完成标准：至少一条新手任务和一条主线任务从正式接取走到完成、交付、奖励和重连，
全过程只能使用 typed console command 和生产 FlatBuffers 链路。

## P0-B：真实 BOSS 与战斗闭环

素材 gallery 不能替代战斗行为。

- [ ] 在正式地图按权威数据生成已确认 BOSS，不使用 debug preview actor。
- [ ] 断言 BOSS 名字、颜色、血条、尺寸、脚底 anchor 和遮挡顺序。
- [ ] 覆盖 idle、移动、攻击、受击和死亡的方向与动画。
- [ ] 玩家接近后触发正确仇恨与攻击规则。
- [ ] 玩家技能命中 BOSS，BOSS 生命和血条按服务端结果变化。
- [ ] BOSS 攻击玩家，覆盖受伤、死亡和复活。
- [ ] 覆盖 BOSS 死亡、掉落、任务计数、队伍归属和奖励。
- [ ] 区分 `BossKind`、怪物品阶、地图颜色和任务关联，禁止互相推断。
- [ ] 对 173 个高优先级候选执行一次干净的统一 gallery run，并继续人工确认分类。

完成标准：至少一个正式 BOSS 完成 spawn → engage → 双向战斗 → death → loot/reward，
并留下 typed trace、状态快照和连续动画。

## P0-C：移动和客户端位置一致性

当前 10 秒移动不再回弹，但生产链路仍混用旧 `Run/Move/Stand` 与已定义的 Movement v2。

- [ ] Server 正式处理 `C2sMoveCommand`，返回带 sequence、reason 和 position 的
  `S2cMoveAck`。
- [ ] Bevy 客户端完全切换到 Movement v2 后删除旧 `Run/Move/Stand` 发送路径。
- [ ] 增加“走一次、停下、再走”回归。
- [ ] 增加快速八方向切换和朝向动画断言。
- [ ] 增加碰撞、地图边界、传送后继续移动。
- [ ] 注入延迟的旧位置和 correction，证明旧 snapshot/ack 不会导致 snap-back。
- [ ] 增加移动中断线重连、丢包、乱序和延迟测试。
- [ ] 增加双玩家 remote interpolation 测试。
- [ ] 增加 1 分钟和 5 分钟低密度 soak。

完成标准：本地 prediction 只由显式 ack/correction 校正，initial/resync snapshot 不会重复覆盖
本地移动；所有拒绝都有 typed reason 和可复现测试。

## P0-D：当前前端视觉和交互 Bug

- [ ] 校准小地图世界比例、viewport、玩家 marker 和跟随行为。
- [ ] 固定 zoom level、camera bounds 和 16:9/4:3/紧凑视口。
- [ ] 增加地图地面类型和建筑/道路/树木完整性断言，防止全草地或只剩地面。
- [ ] 修复并测试玩家/怪物/BOSS 名字 offset、血条 anchor 和重叠 z-order。
- [ ] 增加人物在建筑/树木前后移动的遮挡顺序场景。
- [ ] 完成坐骑 sprite 编码、客户端消费和骑行移动表现。
- [ ] 覆盖 loading、资源缺失、加载失败和明确 fallback UI。
- [ ] 最终确认职业显示口径。当前原版证据和代码使用 `释家/道家/儒家`，旧覆盖矩阵中
  `世家/道家/儒家` 的条目必须在确认后统一，不能长期保留互相冲突的断言。

完成标准：地图、HUD、人物 overlay 和小地图拥有 typed geometry/asset/layer assertions，
不依赖人工肉眼才能发现明显回归。

## P0-E：技能与战斗语义

166 个动画证明表现链路可达，不等于技能效果正确。

- [ ] 战斗执行器开始消费 catalogue 中的 typed semantic plan。
- [ ] 迁移 `TargetResolver`：阵营、死亡状态、范围和目标数量。
- [ ] 迁移 16 种 `DeliveryResolver`：方向、飞行、范围、分段命中和多目标集合。
- [ ] 组合实现 `OutcomeExecutor`：伤害、治疗、Buff、Debuff、控制、护盾、反弹、免疫、
  转换、召唤、复活、隐身、位移和清冷却。
- [ ] 对每个主动技能断言释放接受/拒绝、资源消耗、冷却、目标、服务端效果和 client apply。
- [ ] 对持续效果断言 timer、属性变化、到期、死亡清理和重连恢复。
- [ ] 对被动和生活技能断言正确入口，禁止伪装成主动施法。
- [ ] 使用同一份修复后的 release WASM 从零重跑全部 166 技能。

完成标准：覆盖率按“声明的 outcome 是否被服务端执行并被客户端观察”计算，而不是按是否生成
GIF 计算。

## P0-F：声明式测试系统可靠性

- [ ] 实现 typed semantic render diff：组件、逻辑布局、颜色角色、素材、层级和动画轨道。
- [ ] 实现 temporal frame diff：逻辑时间、requested frame、displayed frame 和 fallback reason。
- [ ] 为失败场景自动保存最后一帧、typed wire trace、Server state 和 UI/render projection。
- [ ] 生成一个跨场景、技能、BOSS、UI 的顶层分类 Dashboard。
- [ ] 报告记录 commit、schema version、WASM hash、浏览器、视口和运行时间。
- [ ] 固化双 Mac shard 的隔离 Server、各自的 SQLite 存储文件和独立 simulation clock。
- [ ] 建立 smoke/nightly 分层执行策略；最终产物继续通过 Tailscale `serve-lib` 审阅。

## P1：核心玩家工作流

### 技能栏与角色

- [ ] 快捷技能栏拖放、替换、热键和重连持久化。
- [ ] 冷却、法力/资源消耗、非法目标和距离反馈。
- [ ] 所有可加属性、多点分配、取消、确认和重连。
- [ ] 升级、经验、死亡、复活、性别和职业组合。

### 背包、装备与经济

- [ ] 物品堆叠、拆分、合并、交换和边界页行为。
- [ ] 使用消耗品、丢弃/销毁确认、tooltip 和装备限制。
- [ ] 装备对派生属性的影响、耐久、损坏和修理。
- [ ] 仓库存取、容量、金钱转移和重连。
- [ ] 商店购买、出售、余额不足和回购。
- [ ] 两客户端交易：报价、确认、取消、完成、掉线回滚和守恒。
- [ ] 摆摊和跨玩家结果的生产 E2E（拍卖行已于 2026-11-17 删除，原版没有）。

### 生活技能

- [ ] 制造/采集入口、材料消耗、受控进度、产出和失败。
- [ ] 生活技能经验、升级和重连。

## P2：社交和覆盖广度

- [ ] 附近玩家和查看角色资料。
- [ ] 队伍邀请、接受、队长、踢出、离开、解散和重连。
- [ ] 好友、黑名单、在线状态和删除。
- [ ] 聊天发送、接收、频道、隐私和错误处理。
- [ ] 公会创建、邀请、权限、捐献、离开和重启恢复策略。
- [ ] 婚姻、宠物、排行榜、问题系统和辅助窗口。
- [ ] 全地图 catalogue、浏览器矩阵和更多分辨率。
- [ ] 审阅剩余 272 个 P2 BOSS/怪物候选。

## 延后：JSON validation 与转换基础设施

这项工作保留，但不阻塞当前游戏机制闭环。

- [ ] 为每类 JSON 声明和存档定义稳定的 `schema_version` 与明确根类型。
- [ ] 选择并固化 validation 入口：FlatBuffers schema JSON parser、生成的 typed decoder，或
  等价的严格 schema validator；禁止手写宽松字段猜测。
- [ ] 建立 `JSON → validated typed model → FlatBuffers` converter。
- [ ] 对缺字段、未知 enum、溢出、重复 ID、无效引用和版本不兼容 fail closed。
- [ ] 为 converter 建立 valid/invalid fixture、错误路径和确定性输出测试。
- [ ] 网络发送前验证最终 FlatBuffers identifier、root type 和 required invariants。
- [ ] SQLite 存储里的 JSON 使用 versioned envelope、原子写入和加载验证；不再要求仅为格式统一而迁移成
  FlatBuffers blob。
- [ ] 为最后一个受支持旧版本保留显式 migration；不能静默解释未知版本。
- [ ] 保持 executable no-JSON-serving guard：拒绝 `.json` route、JSON media type 和
  WebSocket text frame。
- [ ] Asset Registry typed 化继续暂缓；JSON declaration 允许保留，但必须校验 stable ID、
  重复项和资源引用。

完成标准：JSON 可以安全地作为人类可编辑配置或 durable storage；任何进入运行时或网络的数据
都有可重复的 validation/conversion 证据，且生产服务永不直接返回 JSON 游戏结构。

## 工程与文档债务

- [ ] 更新 `FBS_CUTOVER.md` 的历史状态；typed C2S 已完成大部分，Movement v2 是独立剩余项。
- [ ] 归档不再采用的 Lightyear migration plan。
- [ ] 重新审计 69 个 C2S operation 的真实生产 E2E 覆盖；旧数字早于当前场景 Harness。
- [ ] 将旧 standalone `xlqy3-e2e` 明确改名为 protocol simulation，避免把测试替身算作生产 E2E。
- [ ] 继续拆分 `session.rs`、`world.rs` 和 `task_ir.rs`，每个机械切片保持生产 E2E 通过。
- [ ] 修复 FlatBuffers 重复 bindings、增量构建和 generated warning；这些是编译效率工作，
  不阻塞玩法闭环。
- [ ] 处理刷新时 `already online` 的普通会话接管策略。
- [ ] 将当前本地 checkpoint 推送到约定分支；在用户明确要求前不部署。

## 执行顺序

1. 任务完整生命周期。
2. 正式 BOSS 与战斗闭环。
3. 移动协议和前端位置/地图 Bug。
4. 技能 outcome 执行和验证。
5. 背包、装备、经济和生活技能闭环。
6. 社交、地图广度和跨浏览器覆盖。
7. JSON validation/converter、构建性能和其他基础设施债务。

每一阶段仍遵守原有评审规则：先建立确定性复现和 typed assertion，完成后生成截图/动画与状态
快照给用户审阅，批准后再进入下一阶段。
