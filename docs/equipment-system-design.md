# 装备系统重构设计（2026-11-16，已定稿）

## 问题

现在的装备升级是原版的写法：每个等级段 × 每个品类一份脚本（`\Task\活动\60级神.txt` 等），
里面是 34 组 `CompString($Name,"霜冥刃") → SetItemName("古锭刀")` 的 if/else。0–90 级全部支持后
一共 45 份脚本、306 组名字对照。问题：

- 「这是一件 50 级释家男刀」这种信息没有地方表达，只能靠名字查表。
- 玩家要自己在菜单里选「等级段 + 品类」，选错了就什么都不发生（原版行为）。
- 升级、掉落、商店、测试世界、仙侣助手都各自按名字写死装备。

## 关键事实：属性从哪里来

属性不是公式算出来的，而是原版物品表（`catalogue`，2114 件）里每件装备各自写死的：

| 等级 | 0 | 10 | 20 | 30 | 40 | 50 | 60 | 70 | 80 | 90 |
|---|---|---|---|---|---|---|---|---|---|---|
| 释家男刀 攻击 | 33 | 47 | 61 | 76 | 90 | 104 | 118 | 294 | 358 | 435 |
| 道家袍 防御 | 33 | 53 | 74 | 94 | 115 | 135 | 156 | 402 | 494 | 607 |

60 级以前近似线性，70 级起是人工跳档。所以**基础属性必须继续用原版数据**，不能改成公式，
否则平衡会变。但结构是完全规整的：每个「部位 + 职业 + 性别」每 10 级正好一件
（部位有固定偏移：武器/衣服 0、头盔 2、护腕 4、鞋 6、饰品/戒指 8），
这条规则精确复现原版全部 102 组升级对照。

## 设计：模板 × 实例 两层

**1. 装备模板（基础层，只读，来自原版物品表）**
每件装备 = 一个模板，属性、需求、价格、图像都照原版。新增两个派生字段：

- `line`：装备谱系，例如 `weapon/释/男/main`、`ring/通用/男/main`、`ring/通用/男/君子钻戒`。
- `tier`：等级段 0, 10, …, 100（取需求等级向下取整到 10）。

于是「50 级释家男刀」= `line("weapon/释/男/main").tier(50)` → 闪电刀，可以直接寻址。
特殊系列是独立谱系：天字武器、婚服、荣誉之戒等是只有一级的谱系（不能升级），
君子/淑女钻戒、启缘/缘启戒指是各自的谱系。

**2. 装备实例（玩家手里那一件）**
引用模板 id，加上原版的实例属性：品类（凡/法/宝/仙/神）、品质、强化星级、镶嵌孔与宝石、
神器随机属性、耐久、绑定/交易标志、期限。实际属性 = 引擎已有的公式（基础属性 × 品类/品质
+ 强化 + 宝石 + 随机属性），这部分 `equipment.rs` 已经是原版算法，不改。

**3. 升级 = 换模板、留实例**
`upgrade_plan(实例) -> 计划 | 拒绝原因`：

- 目标 = 同谱系的下一个 tier；没有下一级 → 「该装备无法升级」。
- 花费 = 一张表 `(tier, 品类) → 宝石, 数量`（凡→破碎 … 神→完美；1,1,2,3,4,4,5,10,15），
  允许按谱系覆盖。
- 保留：星级、品类、品质、孔和宝石、随机属性、标志（与原版 `SetItemName` 一致）。
- 原版的检查顺序和提示文字保留（品类、合成栏只能一件、「X不足N个」单堆计数）。

**4. 欧冶子**
菜单从「选等级段 → 选品类」改成一步：放入装备 → 服务端算出计划 →
显示「目标装备、属性对比、所需宝石」→ 确认。不会再选错档位。
网络上是新的 FlatBuffers 消息（预览 / 确认），不走 JSON。

**5. 数据**
`data/items/equipment_lines.json`（schema_version 1）由 `tools/build_equipment_lines.py`（原 `build_equipment_upgrades.py`）
的规则从物品表生成：每个谱系的成员列表 + 花费表 + 例外清单。启动时校验，失败即拒绝启动
（未知物品、部位/职业/性别不一致、tier 不连续）。取代现在的 `equipment_upgrades.json`
和 45 份合成脚本；原版 60/70/80 脚本留在 IR 里但不再被欧冶子调用。

**6. 顺带受益**

- 测试世界可以写 `{ "line": "weapon/道/女/main", "tier": 50 }`，不用写名字。
- 掉落、商店、仙侣助手「穿更好的装备」都可以按谱系和等级找装备。
- 存档不变：实例仍引用同一个模板 id，不需要迁移。

## 用户决定（2026-11-16）

1. 欧冶子改成「放入即预览」的一步流程。
2. 升级后耐久补满（上限取新装备的定义，当前值 = 上限）。
3. 暂不开放 90→100；最高升到 90 级段。
4. 属性公式只用来做数据校验，不用来生成新装备。
5. 补差价（2026-11-16 追加）：升级时额外收取「已做过的炼化和强化」在新旧装备上的价差，
   堵住「低级时便宜地炼化/强化、再升级」的漏洞（见下方「补差价」）。

## 用户决定（2026-12-07）：强化不提高等级要求

**规则：强化多少星都不加等级要求。** 装备的「需要等级」永远是它原来的等级（模板等级；宠物是宠物等级
减去忠诚超过 150 的部分，最低 1）。装备和宠物都一样，以后所有强化都按这条走。

- 原版（`SpcCanEquipItem`、`KmItem::CanEquip`、`KmItem::GetHint`）是「需要等级 = 原等级 + 星级 × 2」，
  比如 10 级、7 星的宠物要 24 级才能装备；现在 10 级就能装。
- 代码里只有一处定义：服务端 `equipment::equip_level_requirement`。装备校验、欧冶子「神兵工坊」
  升级预览、装备谱系升级预览都用它；客户端物品提示（`client/crates/core/src/view.rs`）的「需要等级」
  也不再加星级。
- 测试：`equipment::tests::enhancement_stars_never_raise_the_level_requirement`（10 星装备在原等级就能穿，
  低一级不能），以及宠物、新手宠物、物品提示的对应测试。

## 实现（2026-11-16 已完成）

**数据**：`data/items/equipment_lines.json`（`format = xlqy-equipment-lines`，schema_version 1），
由 `uv run tools/build_equipment_lines.py` 从 `xlqy3/data/items/catalogue.json` 生成（`--check`
检查是否过期）。内容：`classes`（品类 → 宝石）、`costs`（`(tier, 品类) → 宝石, 数量`，tier 0…80，
没有 90 行）、`lines`（55 条：34 条主线 `<部位>/<职业>/<性别>/main` 可升级，21 条特殊谱系不可升级）、
`lint_exceptions`（原版数据里 4 处鞋子的生命/体力下降，保留为数据）。工具断言规则正好重现原版
60/70/80 全部 102 条对应。测试：`tools/tests/test_build_equipment_lines.py`。

**服务端**（`server/crates/server/src/equipment_lines/`）：

- `catalogue.rs`：启动时载入并校验，失败即拒绝启动（未知版本/字段/物品、部位/职业/性别不符、
  tier 与需求等级不符、tier 不连续、一件装备属于多个谱系、缺少或多出花费行、宝石不能一叠放下）。
  接口：`line_of(模板 id)`、`tier_of(模板 id)`、`line(id).tier(n)`、`successor(tier)`（≤ 90）。
- `lint.rs`：数据校验——主线上每次升级需求等级 +10，基础属性不下降（只允许声明的例外，
  例外不再出现也报错）。公式只校验，不生成装备。
- `plan.rs`：`upgrade_plan(实例) -> Result<计划, 拒绝>`、`apply_upgrade`、`preview`。检查顺序：
  品类 → 合成栏只能一件 → 可否升级（「该装备无法升级」）→ 单叠宝石「X不足N个」→
  「升级所需金钱不足」→「升级所需元神不足」。执行：扣宝石（那一叠）、金钱、元神，换模板
  （`task_ir::reload_source_comb_item`，同原版 `SetItemName`），耐久补满。
- 网络与会话：`session/equipment_upgrade.rs`；欧冶子对话 `task_ir/ouyezi_upgrade.rs` 把 Proc B
  「我要升级装备」整个分支替换为 `OpenEquipmentUpgrade()`，强化装备和升级宝石说明不变。
  窗口只在对话打开后、同一地图上有效；确认时服务端重算计划，目标与预览不同则回 `Stale`。

**协议**（`schema/protocol/equipment_upgrade.fbs`）：`C2sEquipmentUpgrade{action: Preview|Confirm|Close,
target_template_id}`、`S2cEquipmentUpgradePreview{reject, message, current, target, gem, gem_count,
gem_available, stats[], gold_cost, gold_available, numen_cost, numen_available}`、
`S2cEquipmentUpgradeResult{ok, reject, message, item, gem, gem_count, gold_spent, numen_spent}`。
属性对比用实例实际数值（品类/品质/绑定/星级都算上）。

**客户端**：`client/crates/wire/src/equipment_upgrade/`（编解码，未知值失败）、
`client/crates/core/src/equipment_upgrade/`（窗口状态与投影）、`client/src/screen_ui/equipment_upgrade/`
（原版 KmChoice 面板样式：当前/目标装备、属性对比、升级宝石/金钱/元神三行和现有数量、确定/取消；
不能升级时确定变灰并显示原因），native 与 WASM 共用。

**补差价**（`equipment_lines/plan.rs` `gap_charge`，价格函数与炼化/强化共用
`crafting.rs` `refinement_step_cost` / `enhancement_attempt_cost`）：

- **2026-12-17 主人定**：炼化差价不再收，只收强化差价，元神按新单价（八分之一，进一）算；
  开关在 `data/items/enhancement_changes.json` 的 `upgrade_charge`，原因写在文件里。
- 炼化（开关打开时）：对已经走过的每一步（分数 1 … 品类×5+品质，同 CombRefine），收
  「目标装备上这一步的价格 − 当前装备上这一步的价格」（金钱和元神各算）。两边都按物品当前星级算强化倍率。
- 强化：对已有的每颗星（第 1 … 当前星级颗），收「目标装备上那一次强化的价格 − 当前装备上的价格」，
  即 `系数 × 需求等级差 × 品类`；按确定的单次价格，不按成功率折算；强化宝石不再收。
- 每一步的差价不为负。例：60 级宝器（品质 1，分数 11）+2 星的霜冥刃升到古锭刀，
  以前是炼化差价 50 × 54 000 = 2 700 000 金钱和元神，强化差价 6 000 金钱、600 元神；现在只收 6 000 金钱、75 元神。
