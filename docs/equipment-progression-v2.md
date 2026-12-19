# 装备改造第一批（2026-11-19）

实现 `docs/design/afk-quest-reward-design.md` 第 7.4 节（强化保底）、第 9 节和第 10 节决定
15、21–26。服务端代码在 `server/crates/server/src/equipment_progression/`。

## 1. 新手大礼包改为仙器（决定 21、26）

- 8 件装备和坐骑：60 级**仙器**（类别 3）、极品、强化 0、满耐久、认主。随机属性照原版
  `SetItemAppe` 仙器规则各随机一位（提高 0–3、增加 20–22、附加攻 12–14、防加防 16–18、
  摄取 8–10），**不带**卷轴特效。宠物雪刃虎不变。
- 代码：`starter_pack/open.rs`（`contents_for` 接收随机源）。详见
  `docs/new-character-starter-pack.md`。
- 已按旧礼包（神器满buff）创建的角色保留不动。

## 2. 取消「所有神器极品满buff」（决定 22）

`generosity_policy/` 整个删除：掉落、脚本给物品、藏珍阁、脚本改合成栏物品都不再把神器改成
极品满buff，全部按原版数值。原版掷骰表移到 `equipment_progression/classes.rs`。已有物品不改。

## 3. 藏珍阁下架（决定 24）

「卷轴」页下架 21 种：19 种单项属性卷轴（设计文档写 18 种，实际原版是 19 种：回复生命/体力/
法力、提高精神/力量/体质/敏捷、附加生命/法力/体力、增强冰防/电防/火防、增强冰攻/电攻/火攻、
摄取生命/法力/体力），以及极品卷轴、七宝卷轴。

做法：写在 `data/items/shop_changes.json` 的 `removed` 里（见 `docs/shop-changes.md`），
`data/items/shops.json` 仍是原版商店文件的逐字副本（`tools/parity_audit/world.py` 不需要例外）。
剩下 10 种卷轴按原顺序重新排满格子。这些名字仍在 `m_ShopItem` 名单里（交易时照原版打
藏珍阁标记）。原先的 30 天限时效果已在 2026-11-21 取消：存档 v12 把玩家手里的 19 种单项属性
卷轴 1:1 换成对应的单属性宝石（见 §4）；已有的极品卷轴、七宝卷轴照原版脚本使用（七宝卷轴仍是
花雨洞二层的入口）。

## 4. 单属性宝石无限叠加镶嵌（2026-11-21，取代原「30 天限时特效」与旧属性卷轴）

- **移除限时特效与旧属性卷轴**：原 30 天 `timed_effects` 系统（`timed_effects.rs`、登录/每分钟过期清理、`TimedItemEffect` 协议表、Tooltip 限时行）全部删除；存档升级到 **Version 12**，加载旧存档时自动把残留 `timed_effects` 永久并入 `appearance_flags`，并把背包/仓库/生活技能栏里的 19 种旧属性卷轴 **1:1 转为对应单属性宝石**。
- **19 种单属性宝石**：在 `data/items/extension_items.json` 注册，复用原版 19 种宝石图标，可堆叠、不绑定。
- **规则声明**：`data/items/equipment_inlay.json`（`xlqy-equipment-inlay` v1，启动 fail-closed 校验），覆盖全部 19 条属性，分 T1–T5 五档（基础消耗 `1/2/3/4/5` 颗），**装备和坐骑通用**，取消旧孔位上限。
- **指数消耗 + 纯加法叠加**：单件装备同条属性当前已叠 `n` 层时，下一层消耗 `base_cost × 2^n` 颗对应宝石；叠加值直接按固定值加法计入角色属性（不吃 16 星强化倍率），装备升级与锻造神器完整继承 `inlay_stacks`。
- **每日活动随机产出**：`RewardEntry::RandomInlayGem` 按 T1–T5 权重随机抽取宝石，接入每日活动任务（爬塔/灵兽谷/御风台各 1 颗）、每日任务（3 个各 1 颗）与周常宝箱（200/350/500 档分别 2/3/5 颗）；2026-11-22 起每日签到 1 颗、累计签到 7/14/21/28 天 2/3/3/5 颗、活跃度 40/80/100 点宝箱 1/1/2 颗（`rewards/tables.rs` 的 `随机属性宝石` 占位，领取时按同一权重抽取，见 `docs/rewards-core.md`）。客户端活动中心「玩法介绍」页有镶嵌说明。
- **协议与 UI**：`schema/protocol/equipment_inlay.fbs`（`C2sEquipmentInlay` / `S2cEquipmentInlayState`）；在生活技能栏点「镶嵌」弹出独立面板；Tooltip 改为合并显示 `宝石镶嵌 共N次` 与 `镶嵌：属性 +X（镶嵌×N）`。

## 4.5 凡器以上装备批量回收（2026-11-21）

- **配置声明**：`data/items/equipment_recycle.json`（`xlqy-equipment-recycle` v1，启动 fail-closed 校验）。结合华中地图大量蓝怪（如衡山山洞 212 只、洞庭湖底/桐柏山秘道 112 只，`denominator=1` 必掉 1~4 件装备）压低概率并加每日材料上限：
  - **法器（绿，class 1）**：1,000 铜钱 + 1 元神 + 0.1% 强化宝石
  - **宝器（蓝，class 2）**：3,000 铜钱 + 5 元神 + 0.5% 强化宝石 / 0.2% 洗练石
  - **仙器（紫，class 3）**：10,000 铜钱 + 30 元神 + 5% 强化宝石 / 3% 洗练石 / 1% 随机属性宝石 / 1% 神器碎片
  - **神器（金，class 4）**：50,000 铜钱 + 150 元神 + 必得神器碎片 ×1（70级+给 70级神器碎片）+ 30% 洗练石 / 15% 随机属性宝石
- **每日回收材料上限**：角色每日通过回收最多产出 `2` 颗强化宝石、`1` 颗洗练石、`1` 颗随机属性宝石（铜钱与元神不限，神器必得碎片不限），计数存在 `EquipmentProgress`。
- **安全保护**：仅回收背包中未穿戴、未认主/绑定、无强化星级、无镶嵌、无洗练、无坐骑升阶的装备/坐骑（允许直接回收未鉴定装备）。
- **入口与协议**：`schema/protocol/equipment_recycle.fbs`（`C2sEquipmentRecycle` / `S2cEquipmentRecycleState`）；背包栏「整理」旁新增「回收」按钮打开批量回收面板。

## 5. 锻造神器（第 9.3 节）

欧冶子装备窗口增加「锻造神器」模式（窗口左下按钮切换「锻造神器 / 装备升级」）。

- 条件：合成栏只放一件**仙器**装备或坐骑。
- 保留：模板（等级）、强化星级、品质、认主、孔和宝石、限时特效、洗练属性、非掷骰的永久位。
- 重新生成：神器随机属性按原版 `SetItemAppe` 神器规则各随机一位（预览里看不到结果）。
  新掷出的位如果原来是限时特效，就变成永久。耐久按新类别补满。
- 消耗（可调）：60 级以下用神器碎片 ×10，70 级起用 70级神器碎片 ×10（单堆计数，同升级）；
  金钱 20000 × 需求等级，元神 500 × 需求等级（60 级：120 万金钱、3 万元神）。
- 检查顺序：类别 → 合成栏一件 → 碎片 → 金钱 → 元神，提示「只有仙器装备和坐骑可以锻造成神器」
  「神器碎片不足10个」「锻造所需金钱不足」「锻造所需元神不足」。确认时服务端重算，目标变了回 Stale。
- 写日志 `EquipmentForged`；奖励账本写一行 `forge_artifact:<神器>`（铜钱、元神为负数，物品列是用掉的碎片）。
- 协议：沿用 `equipment_upgrade.fbs`，追加 `EquipmentUpgradeMode`（`Upgrade`/`ForgeArtifact`）、
  `C2sEquipmentUpgrade.mode`、预览/结果的 `mode`、`EquipmentUpgradeItem.item_class`、
  拒绝原因 `NotForgeable`。旧客户端不带 mode，默认是升级。

## 6. 洗练（第 9.5 节，决定 25）

- 新物品**洗练石**：`data/items/extension_items.json`（版本化声明，`item_extensions.rs` 启动时
  校验，失败拒绝启动）。复制强化宝石的类型、图标、叠放规则，换名字、编号
  `item/extension/洗练石`、说明，不能使用、不卖。客户端从 FlatBuffers 物品目录拿到它。
- 规则：`data/items/equipment_refine.json`（`xlqy-equipment-refine` 版本 1，
  `refine_declaration.rs` 校验格式、版本、每个字段、品质顺序、权重和为 100、每种属性四档数值
  区间且不低于下一档）。
  - 仙器 2 条、神器 3 条（装备和坐骑），其他类别没有。
  - 品质：普通 60、优秀 28、稀有 10、传说 2。
  - 属性池：物攻/法攻/物防/法防/生命/法力/体力/命中/躲避百分比（按角色最终数值加成），
    火/电/冰/毒系攻击和防御点数。
  - 保底（每个角色，存档）：连续 20 次没出稀有，下一次第一条未锁的至少稀有；连续 100 次没出
    传说，下一次必出传说。
- 流程：放入装备 →「洗练」（消耗 1 个洗练石，每锁一条多 1 个）→ 服务端重洗所有未锁的条目，
  生成候选并**保存在服务端** → 玩家「保留」（替换）或「放弃」。候选未处理时不能再洗；
  关闭窗口、重新对话或断线即放弃。保留时装备变了回「装备已经变化，请重新洗练」。
- 出传说：全服系统消息「恭喜『某某』在欧冶子处洗练某装备，得到传说属性：……」。
- 保留写日志 `EquipmentRefined`。奖励账本：每次洗练写 `refine_roll:<装备>`（物品列是用掉的洗练石），保留写 `refine_keep:<装备>`。
- 洗练石来源（藏珍阁不卖）：

  | 来源 | 数量 |
  |---|---|
  | 60 点活跃宝箱 | 1 |
  | 100 点活跃宝箱 | 2 |
  | 累计签到 7 / 14 / 21 / 28 天 | 1 / 2 / 2 / 3 |
  | 通天塔第 5/15/25 层本周首通（含扫荡） | 各 1 |
  | 通天塔第 10/20/30 层（守关）本周首通（含扫荡） | 各 3 |
  | 通天塔周结算宝箱（5/10/15/20/25/30 层档） | 1/2/3/4/5/6 |

  数值在 `server/crates/server/src/rewards/tables.rs` 和 `data/dungeons/tower.json`。
- 洗练属性永久，升级、锻造神器都保留，穿戴时计入属性（`equipment.rs` `recalculate_player`）。
- 协议：新文件 `schema/protocol/equipment_refine.fbs`：`C2sEquipmentRefine{action, lock_mask}`、
  `S2cEquipmentRefineState`；物品表 `ItemSlot`/`SnapItem` 追加 `timed_effects`、`refine_lines`
  （`common.fbs` 新表 `TimedItemEffect`、`RefineLine`，枚举 `RefineStat`、`RefineTier`）。
- 界面：桌面端欧冶子窗口右下「洗练」按钮打开洗练面板（同一个 KmChoice 面板样式：每条当前
  属性和候选、锁定、消耗、保底计数；洗练/保留/放弃/返回）。网页端没有欧冶子窗口，只在物品详情
  里显示洗练属性和限时特效（共用提示代码）。

## 7. 强化保底（决定 15）

每次强化失败，保底点 + 这一星的成功率（至少 1）；满 200 点下一次必成，成功后清零。
所以 40% 的星最多连败 5 次，10% 的星 20 次，1% 的星 200 次（大约是期望次数的两倍）。
每次失败在系统消息里显示「强化保底：x/200（满了下一次强化必定成功）」，触发时显示
「强化保底生效，本次强化必定成功」。点数按角色存档（`PlayerState.equipment_progress`）。

### 7.1 我们自己的强化规则（2026-12-17，`data/items/enhancement_changes.json`）

`data/items/crafting.json` 仍是原版导出，不改。改动和原因都在上面这个文件里，启动时校验
（`crafting/enhancement_changes.rs`，格式、版本、范围、原因、未知字段都查，不对就拒绝启动）：

| 字段 | 现在 | 意思 |
|---|---|---|
| `numen_price.divide_by` | 8 | 元神价 = 原价 ÷ 8，除不尽进一；16 行都一样；金钱和宝石不变 |
| `no_setback_star.value` | 7 | 7 星以下失败不掉星，从上面失败也不会掉到 7 星以下 |
| `daily_sure_success.below_star` | 10 | 每日必成：每个角色每天第一次强化 10 星以下的物品必定成功 |
| `upgrade_charge` | 炼化不收，强化照收 | 装备升级的补差价 |

每日必成用掉的日子存在 `PlayerState.enhance_sure_day`（日编号同每日清零）。旧存档没有这一项，读出来是
「没用过」；旧服务器读新存档会忽略它，存档版本不变。它和保底互不影响：必成那一次不用、也不清保底点数；
幸运符、强化保护、强化灵符都不扣。

协议：`S2cEquipmentUpgradePreview` 末尾追加 `enhance`（`EnhanceTable`，16 行实际规则和今天必成还在不在）。
0.8.41 的客户端读不到它，仍按自己抄的原版表显示。

## 8. 存档

`PLAYER_SAVE_VERSION` 10 → 11：`ItemSlot.timed_effects`、`ItemSlot.refine_lines`、
`PlayerState.equipment_progress`（强化保底点、洗练保底计数）。旧档按第 4 节迁移一次。
未知的洗练属性或品质读档失败（拒绝），不会猜。

## 9. 日志类型

`PlayerLogKind` 新增 40 `EquipmentEffectExpired`、41 `EquipmentEffectApplied`、
42 `EquipmentForged`、43 `EquipmentRefined`（40–49 留给装备成长，避免和同时开发的其他功能撞号）。
