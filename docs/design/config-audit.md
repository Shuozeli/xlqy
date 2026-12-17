# 哪些数值应该做成配置（2026-12-17）

主人 2026-12-17 定：「2要做成配置文件，还要过一遍代码系统性找一下哪些应该也是配置文件」。
商店部分已经做完，见 [商店改动配置](../shop-changes.md)。这份文档列出其余写在代码里的游戏数值，
每一条说明要不要搬、搬到哪里、先做哪一批。这里只是清单，除商店外都还没有动手。

## 判断规则

要搬成配置，至少满足一条：

1. 主人想调它来改变游戏，不应该需要程序员。
2. 同一个数写在几个地方（服务器、客户端文字、攻略），改一处就不一致。
3. 写错会造成损失，例如多发元宝，所以要集中、有原因、启动时检查。

留在代码里：

- **原版公式和常量**，例如强化每星 ×1.15、PK 值 3/100/20、仇杀 30 级、摆摊 20 级、公会创建和退出各 100、
  红名商店价格 ×2/5/10、轻功 500 距离和 3 秒、仇恨和视野距离。它们的依据是原版程序，改它们等于改玩法规则。
- **协议和技术限制**，例如格子数、一组 10,000 个、超时、登录限制、重连保留 60 秒、存档版本。
- **原版脚本里的数**（`data/tasks/task_ir.json`）。它已经是数据，但要和原版一致，不在这里调。

怎么搬：一个主题一个 JSON，有 `format` 和版本，不接受不认识的字段和物品，每条有 `reason`，只在启动时读一次，
不做热加载。客户端的数字由服务器发来，不再自己写一份。

## 总表

| 批 | 内容 | 条数 | 要搬 | 已是配置，只去掉重复 | 以后 | 留在代码 | 只改文字或程序 |
|---|---|---|---|---|---|---|---|
| 1 | 现在就写错的数字和文字 | 9 | 2 | 3 | 0 | 0 | 4 |
| 2 | 同一个数写了两遍以上（不改协议） | 11 | 1 | 5 | 0 | 5 | 0 |
| 3 | 客户端需要服务器发来的数（要加协议字段） | 8 | 4 | 3 | 0 | 1 | 0 |
| 4 | 每日奖励表 | 8 | 6 | 1 | 0 | 1 | 0 |
| 5 | 装备成长的花费 | 4 | 3 | 0 | 0 | 1 | 0 |
| 6 | 挂机和恢复 | 9 | 6 | 0 | 2 | 1 | 0 |
| 7 | 新角色起点 | 6 | 5 | 0 | 1 | 0 | 0 |
| 8 | 活动日历 | 2 | 0 | 0 | 2 | 0 | 0 |
| 合计 | | 57 | 27 | 12 | 5 | 9 | 4 |

工作量：小 = 只动一个模块和它的测试；中 = 涉及几个模块或协议；大 = 要先理清原版脚本。

路径缩写：`S/` = `server/crates/server/src/`，`C/` = `client/crates/core/src/`，
`U/` = `client/src/screen_ui/`，`GC/` = `client/crates/godot-client/src/`，`G/` = `mobile/godot/scripts/`。
行号对应 2026-12-17 的代码。

## 批 1：现在就写错的数字和文字

多数是服务器的值改过，别处的文字没有跟上。不需要改协议（第 4 行想显示层数才要）。第 9 行是计算错误，不是配置问题，一起修。

| # | 数值 | 位置 | 今天的值 | 还写在哪里 | 要搬吗 | 为什么 | 放到哪里 | 工作量 | 风险 |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 周活跃宝箱门槛 | `data/goals/weekly_season.json:7` | 200 / 350 / 500 | `U/activity_hub/weekly_tab.rs:38`<br>`U/activity_hub/weekly_tab.rs:58`<br>`G/UtilitySheets.gd:246`<br>`G/UtilitySheets.gd:250`<br>`GC/mobile_snapshot_impl.rs:2479`<br>`site/pages/home.html:61` | 已是配置 | 官网写的是旧门槛。游戏里的格子用服务器的数，300/500/700 只在数据还没到时出现；「/700」和进度条按一周能拿的上限算，最后一个宝箱其实在 500 | 用 `weekly_chests[].points_required`（已发送） | 小 | 低 |
| 2 | 周活跃给神器碎片的那一档 | `data/goals/weekly_season.json:52` | 500 点 | `C/activity_hub/guide/gear.rs:72` | 已是配置 | 同一个文件第 91 行写的是 200/350/500，自己和自己矛盾 | 改文字，加测试对照 JSON | 小 | 低 |
| 3 | 宠物强化上限 | `S/crafting.rs:30` | +11 | `C/daily_panel/explain.rs:54`<br>`C/daily_panel/explain.rs:79`<br>`C/equipment_workshop/enhance_preview.rs:34` | 是 | 同一页说明里先写 +16 再写 +11。2026-12-16 刚从 16 改成 11 | `data/items/crafting.json`：`pet_star_cap` | 小 | 低 |
| 4 | 通天塔扫荡范围 | `data/dungeons/tower.json:35`<br>`data/dungeons/tower.json:36` | 上周最高层减 5，每天最多 10 层 | `U/activity_hub/dungeon_calendar_tab.rs:50`<br>`U/activity_hub/dungeon_calendar_tab.rs:52`<br>`S/dungeon.rs:1418` | 已是配置 | 客户端说能扫到上周最高层，实际少 5 层。服务器自己的提示也把 5 写死了 | 文字不写层数，或发送这两个数（要加字段） | 小 | 低 |
| 5 | 限时活动「击杀经验双倍」 | `S/world/source_activity_minute/daily_events.rs:25` | 没有双倍，原版只发公告 | `C/activity_hub/guide/daily.rs:89` | 不是数值 | 攻略承诺了不存在的奖励，原版公告也这么说（同一文件第 348 行照原版发）。试炼幻境那一半没有查到倍率，改之前再确认一次 | 改文字 | 小 | 低 |
| 6 | 100 点宝箱内容 | `S/rewards/tables.rs:179` | 神器碎片 1、洗练石 3、随机宝石 2、遗落钥匙 1 | `U/activity_hub/daily_tab.rs:74` | 是（见批 4） | 写着有强化宝石，其实没有 | 用服务器发的宝箱内容 | 小 | 低 |
| 7 | 元宝来源 | `data/goals/weekly_season.json:7` | 80 点宝箱、累签、周活跃、通天塔、成就 | `web-companion/src/ui/welfare/WelfarePanel.tsx:145` | 不是数值 | 网页面板少写了三种来源 | 改文字 | 小 | 低 |
| 8 | 强化保护的名字 | `S/rewards/ambassador.rs:993` | 强化保护 | `G/SecondarySheets.gd:360` | 不是数值 | 手机上叫「保护符」，游戏里没有这件物品 | 改文字 | 小 | 低 |
| 9 | 强化宝石够不够 | `S/crafting.rs:1274` | 必须在同一组里 | `C/equipment_workshop/enhance_preview.rs:123` | 不是数值 | 客户端把几组加起来，显示够了，服务器却拒绝。只看了代码，没有在游戏里重现 | 服务器改成跨组扣，或客户端只数最大一组 | 小 | 低 |

## 批 2：同一个数写了两遍以上（不改协议）

把重复的地方指向唯一一处；客户端留下的数字用测试和 JSON 对照，`C/daily_panel/cards.rs` 已经这样对照 `activity_tasks.json`。

| # | 数值 | 位置 | 今天的值 | 还写在哪里 | 要搬吗 | 为什么 | 放到哪里 | 工作量 | 风险 |
|---|---|---|---|---|---|---|---|---|---|
| 10 | 红名值 | `data/social/pk.json:6` | 3 | `S/social.rs:20`<br>`S/vending.rs:16`<br>`S/session.rs:11513`<br>`S/task_ir.rs:6868` | 已是配置 | 改 `pk.json` 时，摆摊、一处会话检查和一处脚本仍用代码里的 3 | 代码改读 `pk.json` | 小 | 中：改错会影响 PK 惩罚 |
| 11 | 聊天等级 | `S/world_chat.rs:31`<br>`S/world_chat.rs:37` | 世界 20，区域 10 | `S/world.rs:4119`<br>`S/world.rs:4122`<br>`C/reduce/chat.rs:89`<br>`C/reduce/chat.rs:90` | 否 | 原版的值，但服务器写了两遍、客户端一遍 | 共享常量，文字用它拼 | 小 | 低 |
| 12 | 周活跃理论上限 | `S/goals/mod.rs:113` | 700 | `S/goals/declaration.rs:232`<br>`S/afk/declaration.rs:145` | 否 | 由每天 100 点算出来，另两处写死 700 | `7 × POINTS_CAP` | 小 | 低 |
| 13 | 70 级碎片的分界 | `data/items/equipment_recycle.json:15` | 70 级 | `S/equipment_progression/forge.rs:36`<br>`U/equipment_workshop/mod.rs:341` | 是 | 回收和锻造各有一份，改一处会让回收给的碎片用不上 | 和锻造参数放一起（批 5） | 小 | 中 |
| 14 | 副本返回点和时限的后备值 | `data/dungeons/tower.json:5` | 杭州城坐标，600 秒，60 秒 | `S/dungeon.rs:41`<br>`S/dungeon.rs:1038`<br>`S/dungeon.rs:1121` | 已是配置 | 代码里另有一份后备值，平时用不到，改了 JSON 不会跟着变 | 启动时必须有声明，去掉后备值 | 小 | 低 |
| 15 | 强化表（16 行） | `data/items/crafting.json` | 成功率 90%…5%，宝石 1…40 | `C/equipment_workshop/enhance_preview.rs:13`<br>`C/activity_hub/guide/gear.rs:45`<br>`C/activity_hub/guide/gear.rs:46` | 已是配置 | 客户端整张抄了一份。现在一致；改了 JSON，预览就会骗人。**2026-12-17**：我们自己的强化规则在 `data/items/enhancement_changes.json`；客户端改用服务器发来的表，自己那份只给旧服务器用 | 先加对照测试，批 3 改为服务器发送 | 小 | 低 |
| 16 | 宠物资质和坐骑升阶加成表 | `data/items/pet_mount_progression.json` | +3%…+35%；攻 8…100 | `C/view/tooltip_stats.rs:128`<br>`C/view/tooltip_stats.rs:146`<br>`C/daily_panel/explain.rs:66`<br>`C/daily_panel/explain.rs:67`<br>`C/activity_hub/guide/gear.rs:160` | 已是配置 | 物品提示里的属性是客户端按自己的表算的 | 同上 | 小 | 低 |
| 17 | 装备回收所得 | `data/items/equipment_recycle.json:18` | 法器 1000 仙币…神器 50000 | `U/equipment_recycle/view.rs:20`<br>`G/SecondarySheets.gd:655` | 已是配置 | 桌面和手机各写了一遍四行价目 | 同上 | 小 | 低 |
| 18 | 19 个助手商店 | `S/shop/assistant_catalogue/access.rs:26` | 杭州城 19 家 | `C/assistant/items/shop_catalogue/model.rs:27` | 否 | 两边要一起改；不是调数值 | 放进 shared 一份 | 小 | 低 |
| 19 | 初始四维 | `S/db.rs:869` | 释 30/20/30/10，儒 10/10/10/30，道 10/15/20/20 | `client/crates/web-facade/src/projection/create.rs:40` | 否 | 原版的值，创建角色页重复了一遍 | 放进 shared 一份 | 小 | 低 |
| 20 | 攻略和说明里的数字（约 107 行） | `C/activity_hub/guide/gear.rs:44` | basics 30、daily 27、gear 33、explain 17 行 | 两个文件夹的文字，加英文翻译 | 否 | 最容易过时的地方，批 1 有 3 条就出在这里。攻略是成段的话，不适合逐个数字由服务器拼 | 每个主题一个测试，从 JSON 取数后检查文字包含它 | 中 | 低 |

## 批 3：客户端需要服务器发来的数（要加协议字段）

FlatBuffers 只在表的末尾加字段：老客户端不认识就忽略；新客户端遇到老服务器收到 0 或空，就不显示那个数字（`tower_top_floor` 已经这样做）。不改老字段，不会影响已发布的客户端。一次加完，只发一次版。

| # | 数值 | 位置 | 今天的值 | 还写在哪里 | 要搬吗 | 为什么 | 放到哪里 | 工作量 | 风险 |
|---|---|---|---|---|---|---|---|---|---|
| 21 | 强化预览：花费、成功率、失败掉星、星级上限 | `data/items/crafting.json` | 见批 2 | `C/equipment_workshop/enhance_preview.rs:13`<br>`C/equipment_workshop/enhance_preview.rs:56`<br>`C/auto_enhance.rs:25` | 已是配置 | 加一个预览消息，和 `S2cEquipmentUpgradePreview` 同样的做法，客户端的表可以删掉。**2026-12-17 已做**：`S2cEquipmentUpgradePreview.enhance`（元神除数、实际掉星、不掉星线、今天的每日必成）；星级上限还没发 | 新表 `EquipmentEnhancePreview` | 中 | 中 |
| 22 | 强化保底进度和上限 | `S/equipment_progression/enhance_pity.rs:12` | 200 点 | `C/equipment_workshop/enhance_preview.rs:197`<br>`C/equipment_workshop/model.rs:174`<br>`U/equipment_workshop/enhance_tab.rs:94`<br>`U/equipment_workshop/enhance_tab.rs:108`<br>`U/equipment_workshop/mod.rs:342`<br>`C/activity_hub/guide/gear.rs:48` | 是 | 客户端从聊天里的一行文字读进度，翻译或改一个字就读不到 | `data/items/crafting.json` + 上面的预览 | 中 | 中 |
| 23 | 强化幸运符加成 | `S/crafting.rs:601` | +10% | `C/equipment_workshop/enhance_preview.rs:201`<br>`U/equipment_workshop/enhance_tab.rs:112`<br>`G/SecondarySheets.gd:360`<br>`C/activity_hub/guide/gear.rs:47`<br>`C/daily_panel/explain.rs:55` | 是 | 六处各写一遍。没有查到原版是否也是 10 | `data/items/crafting.json` + 预览 | 小 | 中 |
| 24 | 每个来源给多少活跃度 | `S/rewards/mod.rs:39`<br>`S/rewards/mod.rs:54` | 循环 5，在线 5，活动、首领、塔、试炼 10，每日任务 35 | `C/daily_panel/cards.rs:100`<br>`C/daily_panel/cards.rs:240`<br>`C/daily_panel/cards.rs:269`<br>`U/activity_hub/daily_tab.rs:180`<br>`U/activity_hub/dungeon_calendar_tab.rs:213`<br>`G/UtilitySheets.gd:330`<br>`S/rewards/ambassador.rs:1057`<br>`S/afk/activity_text.rs:61` | 是 | 现在只发每个来源的上限，没有发单次点数 | `WelfareSource.points_per_unit` + 批 4 的文件 | 中 | 低 |
| 25 | 试炼每天几次、几个人 | `data/dungeons/trials.json:5` | 每天 2 次，1–5 人，10 分钟 | `U/activity_hub/dungeon_calendar_tab.rs:100`<br>`U/activity_hub/dungeon_calendar_tab.rs:106`<br>`U/activity_hub/dungeon_calendar_tab.rs:213`<br>`G/UtilitySheets.gd:350`<br>`S/rewards/ambassador.rs:841` | 已是配置 | 改了 JSON，三个界面的文字不变 | `DungeonStatus` 加三个字段 | 小 | 低 |
| 26 | 没接的活动任务给什么 | `data/afk/activity_tasks.json:9` | 元神 30、仙币 1 万、宝石 1；周常 300 点 | `C/daily_panel/cards.rs:157`<br>`C/daily_panel/cards.rs:167` | 已是配置 | 有测试对照，所以现在不会错，但改奖励就要发新客户端 | 发未接任务时带上说明和奖励 | 小 | 低 |
| 27 | 客户端的保底写法 `.max(数字)` | `S/rewards/mod.rs:60` | 500 元宝、2 个角色、10 次、50 级 | `U/activity_hub/welfare_tab.rs:248`<br>`U/activity_hub/welfare_tab.rs:250`<br>`U/activity_hub/daily_sections.rs:120`<br>`U/activity_hub/weekly_tab.rs:151`<br>`GC/mobile_snapshot_impl.rs:2519`<br>`GC/mobile_snapshot_impl.rs:2552`<br>`GC/mobile_snapshot_impl.rs:2563` | 否 | 服务器已经发了。主人把上限调低时，客户端仍显示旧的大数 | 去掉 `.max`，收到 0 就不显示 | 小 | 低 |
| 28 | 神兽每秒回血 | `S/pet_mount/divine_regen.rs:25` | 10 点 | `C/item_hint/stats.rs:43`<br>`C/activity_hub/guide/gear.rs:162` | 是 | 主人刚定的新数，很可能再调。物品提示写死 10 | `data/items/pet_mount_progression.json`，发送给提示用 | 小 | 低 |

## 批 4：每日奖励表

主人最常想调的数，而且改错一个就会多发元宝或神器碎片。建议做成一个文件 `data/goals/daily_welfare.json`，启动时检查：物品存在、门槛递增、元宝合计不超过每周上限。宝箱内容服务器已经发给客户端，不用改协议。

| # | 数值 | 位置 | 今天的值 | 还写在哪里 | 要搬吗 | 为什么 | 放到哪里 | 工作量 | 风险 |
|---|---|---|---|---|---|---|---|---|---|
| 29 | 活跃度五个宝箱 | `S/rewards/tables.rs:143` | 20/40/60/80/100 点；80 点给 20 元宝 | `C/daily_panel/explain.rs:43`<br>`C/activity_hub/guide/gear.rs:91`<br>`C/equipment_workshop/model.rs:70`<br>docs/rewards-core.md | 是 | 五档共 14 件奖励写在代码里。2026-12-17 神器碎片每 3 天有 1 天从 100 点移到 40 点，间隔 3 也在这段代码里 | `data/goals/daily_welfare.json` | 中 | 高：直接决定强化宝石和神器碎片的产量 |
| 30 | 100 点宝箱出 70 级神器碎片 | `S/rewards/tables.rs:191` | 1/10 | docs/rewards-core.md | 是 | 几率，想调就要找程序员 | 同上 | 小 | 高 |
| 31 | 每日签到和累签 | `S/rewards/tables.rs:196`<br>`S/rewards/tables.rs:206` | 每天 5 万仙币、50 元神、1 强化宝石、1 宝石；累签 50/80/120/200 元宝 | `C/activity_hub/guide/gear.rs:90`<br>`C/activity_hub/guide/gear.rs:142`<br>docs/rewards-core.md | 是 | 同上 | 同上 | 中 | 高 |
| 32 | 每天活跃度上限和各来源点数 | `S/rewards/mod.rs:37`<br>`S/rewards/mod.rs:39` | 100；见批 3 | 见批 3 | 是 | 决定一天要玩多久 | 同上 | 小 | 中：门槛是 100 的倍数，要一起检查 |
| 33 | 循环任务每天几次 | `S/rewards/mod.rs:40` | 10 次 | `S/rewards/mod.rs:149`<br>`S/rewards/ambassador.rs:635` | 否 | 原版脚本也按 10 次判断，只改这里没有用 | 去掉另外两处写死的 10 | 小 | 低 |
| 34 | 每账号每天几个角色能领宝箱 | `S/rewards/mod.rs:58` | 2 | `S/rewards/ambassador.rs:582`<br>`S/rewards/session.rs:126`<br>`C/daily_panel/explain.rs:43` | 是 | 防小号的开关。四处文字写着两个 | 同上，文字用它拼 | 小 | 中 |
| 35 | 每周元宝上限 | `S/rewards/mod.rs:60` | 500 | `U/activity_hub/welfare_tab.rs:248` | 是 | 元宝总量的闸门 | 同上 | 小 | 高 |
| 36 | 赛季说明 | `S/rewards/ambassador.rs:993` | 10/25/40/50 级奖励、1 点活跃 = 1 积分 | `U/activity_hub/weekly_tab.rs:198` | 已是配置 | 奖励在 `weekly_season.json`，这一长句是手抄的，换赛季就错 | 从赛季表生成文字 | 小 | 低 |

## 批 5：装备成长的花费

放进已有的 `data/items/crafting.json` 和 `equipment_refine.json` 旁边。锻造预览已经由服务器发送每件的花费，所以只有说明文字要跟着改。

| # | 数值 | 位置 | 今天的值 | 还写在哪里 | 要搬吗 | 为什么 | 放到哪里 | 工作量 | 风险 |
|---|---|---|---|---|---|---|---|---|---|
| 37 | 锻造神器的花费 | `S/equipment_progression/forge.rs:34`<br>`S/equipment_progression/forge.rs:37`<br>`S/equipment_progression/forge.rs:38` | 碎片 10，仙币 2 万×等级，元神 500×等级 | `C/activity_hub/guide/gear.rs:62`<br>`U/equipment_workshop/mod.rs:341`<br>docs/equipment-progression-v2.md | 是 | 神器的总价格，主人一定会调 | `data/items/equipment_forge.json` | 小 | 高：调低后神器变多，收不回 |
| 38 | 强化保底上限 | `S/equipment_progression/enhance_pity.rs:12` | 200 | 见批 3 | 是 | 见批 3 | `data/items/crafting.json` | 小 | 中 |
| 39 | 宠物强化上限 | `S/crafting.rs:30` | 11 | 见批 1 | 是 | 见批 1 | 同上 | 小 | 中：玩家已有更高星的保留 |
| 40 | 兑换 10 倍按钮 | `S/task_ir/exchange_batch.rs:21` | 10 | 按钮文字由服务器拼 | 否 | 只是方便，不是平衡 | 留在代码 | 小 | 低 |

## 批 6：挂机和恢复

都只在服务器里用，改配置不用发客户端，除了文字。

| # | 数值 | 位置 | 今天的值 | 还写在哪里 | 要搬吗 | 为什么 | 放到哪里 | 工作量 | 风险 |
|---|---|---|---|---|---|---|---|---|---|
| 41 | 离线挂机比例和时长 | `S/afk/offline.rs:25`<br>`S/afk/offline.rs:27`<br>`S/afk/offline.rs:29` | 70%，免费 8 小时，最多 16 小时 | `S/rewards/session.rs:610`<br>`S/rewards/ambassador.rs:1060`<br>`S/session/afk_requests.rs:81`<br>`site/pages/home.html:56` | 是 | 三处服务器文字和官网各写一遍 | `data/afk/offline.json` | 小 | 中 |
| 42 | 离线每小时上限 | `S/afk/offline.rs:33`<br>`S/afk/offline.rs:34`<br>`S/afk/offline.rs:36` | 元神 600、仙币 10 万、物品 20 件，最多算 7 天 | docs/afk-quests-and-offline.md | 是 | 防刷的闸门 | 同上 | 小 | 高：太高就是印钱 |
| 43 | 每日任务怎么选怪和材料 | `S/afk/daily.rs:33`<br>`S/afk/daily.rs:35`<br>`S/afk/daily.rs:40`<br>`S/afk/daily.rs:45` | 2 个杀怪；低 10 级到高 3 级；材料高 4 级以内 | docs | 是 | 新手觉得任务太难时要调的数 | `data/afk/daily_commissions.json` | 小 | 低 |
| 44 | 神兽每秒回血 | `S/pet_mount/divine_regen.rs:25` | 10 | 见批 3 | 是 | 见批 3 | `data/items/pet_mount_progression.json` | 小 | 中：太高则宠物打不死 |
| 45 | 打坐回复 | `S/effects.rs:194` | 每秒 2% | 设计文档 | 是 | 重制版自己定的 | `data/skills/recovery.json` | 小 | 中 |
| 46 | 减速和定身之后的免疫 | `S/effects.rs:69` | 2 秒 | docs/changelog.md | 是 | 主人定的新规则 | 同上 | 小 | 中：影响所有控制技能 |
| 47 | 复活最少生命 | `S/death.rs:410` | 1/10 | 无 | 以后 | 很少会动 | 同上 | 小 | 低 |
| 48 | 助手放弃打不动的怪 | `S/assistant/combat_progress.rs:18`<br>`S/assistant/combat_progress.rs:25` | 50 次，3 次 | 无 | 否 | 50 是原版的值，3 是防死循环的技术值 | 留在代码 | 小 | 低 |
| 49 | 助手自动开包的顺序 | `S/assistant/auto_open/mod.rs:10` | 11 种礼包 | 无 | 以后 | 物品名单，新增礼包时容易忘 | `data/items/` 下的名单 | 小 | 低 |

## 批 7：新角色起点

一次性的礼物，改错影响每个新角色，所以放后面做、做得仔细。进度模拟工具也要读这些数。

| # | 数值 | 位置 | 今天的值 | 还写在哪里 | 要搬吗 | 为什么 | 放到哪里 | 工作量 | 风险 |
|---|---|---|---|---|---|---|---|---|---|
| 50 | 起始仙币和元宝 | `S/starter_pack/contents.rs:60`<br>`S/starter_pack/contents.rs:61` | 100 万，10 万 | `client/test/cash-shop-pwright.py:40`<br>docs/new-character-starter-pack.md | 是 | 经济的起点 | `data/goals/starter_pack.json` | 中 | 高 |
| 51 | 雪刃虎等级、星级、忠诚 | `S/starter_pack/contents.rs:21`<br>`S/starter_pack/contents.rs:29`<br>`S/starter_pack/contents.rs:31` | 80 级、+11、220 | `C/daily_panel/explain.rs:78`<br>docs/new-character-starter-pack.md | 是 | 星级 12 月已经改过两次（7 → 16 → 11）。读档时也用它升级旧宠物 | 同上 | 中 | 高：读档规则跟着变 |
| 52 | 经验丹、卷轴、四套装备 | `S/starter_pack/contents.rs:39`<br>`S/starter_pack/contents.rs:50` | 经验丹 3，卷轴 5 种，每职业一套 | docs/new-character-starter-pack.md | 是 | 物品名单 | 同上 | 中 | 高 |
| 53 | 经验丹给多少经验 | `S/task_ir/exp_pill.rs:22` | 20 亿 | `S/item_description_fixes.rs:27` | 是 | 物品说明重复了这个数 | 同上，说明用它拼 | 小 | 高 |
| 54 | 生活技能免费等级 | `S/skills.rs:2218`<br>`S/task_ir.rs:4539` | 采矿、采集、剥取 5，其他 1 | docs/new-character-starter-pack.md | 是 | 主人 12-13 定的 | 同上 | 小 | 中：已有角色的点数按它退还 |
| 55 | 飞升丹不再给的礼包 | `S/task_ir.rs:897` | 3 种 | 无 | 以后 | 和「永不出售」一样是名单，但挂在原版脚本上 | `shop_changes.json` 旁边另一个文件 | 小 | 中 |

## 批 8：活动日历

| # | 数值 | 位置 | 今天的值 | 还写在哪里 | 要搬吗 | 为什么 | 放到哪里 | 工作量 | 风险 |
|---|---|---|---|---|---|---|---|---|---|
| 56 | 活动时间表 | `S/rewards/schedule.rs:72` | 21 行每天时间，2 行全天，3 行每周 | `S/operations/calendar.rs:101`<br>`S/rewards/ambassador.rs:916`<br>`C/activity_hub/guide/daily.rs:89`<br>`S/world/source_activity_minute/` 的真实触发时间 | 以后 | 时间抄自原版脚本，真正的触发在另一处代码。只搬这张表会让日历和实际不一致，要两边一起搬 | `data/operations/event_calendar.json` | 大 | 中：错了会让活动不出现 |
| 57 | 活动怪物名单 | `S/world/source_activity_minute/mod.rs:85` | 22 种 | 无 | 以后 | 决定「参加活动」给不给分；漏一种就没有分 | 同上 | 小 | 低 |

## 不是商店的兑换：留在原版脚本

这些 NPC 用一种东西换另一种，价格全部在原版脚本里，Rust 代码只加了「换 10 次」的按钮（`S/task_ir/exchange_batch.rs`）。
不搬，但调经济时要记得它们：

| NPC | 换什么 |
|---|---|
| 仙侣使者 | 1 声望 → 1 强化宝石或 1 精致升级宝石 |
| 多宝道人 | 10 万元神 + 10 万仙币 → 1 神器碎片；70 级碎片 20 万 + 20 万 |
| 藏仙 | 神器碎片 → 神器武器；魔魄 → 随机奖励 |
| 试炼仙子 | 1 万元神 → 1 声望；2000 声望 + 200 万 → 80 级武器 |
| 寿星、混元大仙 | 谪仙露、五行幻石 → 随机奖励 |

两点要主人知道：

- 神器碎片在「永不出售」名单上，但多宝道人按原版用仙币和元神换，这条路仍然开着。
  查过全部原版脚本，收仙币又给「永不出售」物品的只有它这两个脚本（观音托梦收 2000 仙币，但那是每天 3 次的周末活动奖励）。
- 魔魄和谪仙露原来在藏珍阁卖 2 元宝，拿去换可以随机得到经验、元神或仙币。主人 2026-12-17 决定下架。

活动大使整个是重制版的，数值在批 3 和批 4。

## 查了哪里，没查哪里

- 服务器：常量逐个列出来看过（约 600 个），奖励、挂机、目标、副本、装备成长、商店、宠物、新手包等模块读了代码。
- `session.rs`、`world.rs`、`task_ir.rs`、`combat.rs`、`skills.rs` 很大，只按模式搜索（数字比较、价格、等级、几率），可能有漏。
- 没有逐行看：`effects.rs` 的其余部分、传送、GM 命令、技能数据、启动器、Godot 场景文件。
- 第 9 行和批 1 的其他各行是读代码得出的，没有在运行的游戏里重现。
