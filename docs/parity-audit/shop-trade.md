# 商店与交易 — C++ 原版对照审计（只读）

审计日期 2026-11-22。原版：`original/{GameClient/Src,GameServer/Src,blade2/src}`。
重制版：`xlqy-game/` 工作区（含未提交改动）。
下文路径缩写：`C/` = GameClient/Src，`S/` = GameServer/Src，`B/` = blade2/src，
`srv/` = server/crates/server/src，`core/` = client/crates/core/src，`ui/` = client/src/screen_ui。

参考：`docs/cpp-parity-code-review-2026-11-14.md` 已在 `fadcbb2a5` 删除，按 `git show fadcbb2a5^:` 读取。
其 I1–I10、U2（关闭交易窗口取消交易）已核对为已修，本报告不再重复。

注意：`FallItem.cpp` 不是“地面物品”，而是天气粒子（雪花、花瓣）。地面物品的拾取在
`S/GameMain.cpp` `PickUpItem`/`ProcessMapItem`，两者都审了。

## 一、覆盖表

| 原版窗口 / 处理函数 | 文件 | 核对条数 |
|---|---|---|
| KmShop（NPC 商店：布局、鉴定/修理/全鉴/全修、买入流程、卖出流程） | C/Shop.cpp:1-233 | 24 |
| KmItemShop（藏珍阁：元宝显示、领取元宝、买入流程、商品属性） | C/ItemShop.cpp:1-219 | 16 |
| KmItem::DrawHint 价格/耐久/认主/有效期 各行 | B/KmItem.cpp:302-466, 560-600, 964-980 | 10 |
| KmEquip 鉴定/修理光标点击、拆分、金钱显示、扔金钱 | C/Equip.cpp:110-125, 185-300, 370-430, 490-530 | 9 |
| KmSaleItem（我的商店：广告、留言、摆摊/收摊、标价） | C/SaleItem.cpp:1-298 | 20 |
| KmBuyItem（看摊购买） | C/BuyItem.cpp:1-167 | 10 |
| KmStore（仓库：存钱/取钱、物品存取） | C/Store.cpp:1-165 | 10 |
| KmTrade（交易：请求/接受/拒绝、锁定、金钱、确认、取消） | C/Trade.cpp:1-436 | 26 |
| KmFallItem（天气粒子） | C/FallItem.cpp:1-178 | 12 |
| ItemMenu 出售；Option 卖出物品确认/金钱提示 | C/ItemMenu.cpp:98-108；C/Option.cpp:120,248-254；B/KmOption.cpp:54-56 | 4 |
| 客户端金钱变化日志 RecvSpcGold / RecvSpcStoreGold | C/GameMain.cpp:2568-2605 | 4 |
| 打开商店/仓库/藏珍阁；看摊入口 | C/Function.cpp:235-248, 988-993；C/GameMain.cpp:617-690, 3150-3157；C/MpcList.cpp:30-115 | 6 |
| RecvSellItem / RecvBuyItem | S/GameMain.cpp:2793-2935 | 19 |
| RecvBuyShopItem / SendGetGold / RecvGetGold | S/GameMain.cpp:18523-18720 | 14 |
| CheckUpItem / CheckUpAllItem / RepairItem / RepairAllItem / PkRepairItemCost / PkBuyItemCost | S/GameMain.cpp:13044-13190, 19548-19582 | 10 |
| RecvSpcStoreGold / RecvDropGold / RecvDropItem / RecvPickItem | S/GameMain.cpp:2937-3135, 4605-4628 | 10 |
| RecvTradeAsk/Accept/Lock/Gold/Ok/Cancel、RefuseTrade、SendSeeTradeItem | S/GameMain.cpp:3963-4231, 11187-11201, 11692-11701 | 24 |
| 摆摊：RecvSaleItemCost/SaleAd/SaleStart/SaleStop/SeeSaleItem/BuySaleItem/留言/摆摊费用 | S/GameMain.cpp:3880-3962, 10944-11185, 12206-12219 | 26 |
| 地面物品 PickUpItem / ProcessMapItem（保护 30 秒、消失 90 秒） | S/GameMain.cpp:3036-3082, 3150-3175, 212-213 | 7 |
| **合计** | | **261** |

## 二、问题清单

严重度：S1 卡住或坏玩法，或丢物品／丢钱；S2 数字、规则错或缺信息；S3 缺文字或界面细节；S4 外观。

| 严重度 | 条数 |
|---|---|
| S1 | 1 |
| S2 | 7 |
| S3 | 12 |
| S4 | 12 |

---

### SHOP-01 · S2 · 买卖后不显示花了多少钱、得了多少钱（**已报告**）
- **原版**：服务端每次改金钱都会下发 `NM_SPC_GOLD`。客户端 `RecvSpcGold` 按差额写系统日志：增加 ≥10 时显示「你得到了%d仙币」并播放 `拿起.wav`，减少 ≥10 时显示「你失去了%d仙币」（C/GameMain.cpp:2568-2585）。仓库也一样：「你存了%d仙币」「你取了%d仙币」（C/GameMain.cpp:2588-2605）。这条日志就是玩家在商店买、卖、鉴定、修理，摆摊和交易后看到的花费或收入。原版的 `m_GoldTip`（金钱提示开关）只存设置，没有地方读取（B/KmOption.cpp:56），所以这条日志总会显示。
- **重制版**：客户端和服务端都搜不到「你失去了」「你得到了…仙币」「你存了」「你取了」。`ShopResult` 只改 `world.char.gold/store_gold/item_gold`（client/crates/wire/src/decode.rs:5691-5699），`VendingResult` 也只改金钱（decode.rs:5705-5722）。服务端 `gain_messages.rs:19-25` 只播报经验、元神、好感。
- **修复**：在 wire 的 decode 里，凡是更新 `world.char.gold`（库存帧、ShopResult、VendingResult、TradeState 结束）的地方，都按旧值和新值的差额往 `chat_log` 推一行 SYSTEM，文案同原版，阈值 ±10。仓库金钱单独按 `store_gold` 差额推「你存了/取了%d仙币」。建议写一个统一的 `record_gold_delta(world, old, new)`，放在 `client/crates/core/src/action_feedback/`。

**状态：已修复（c080da004）**

### SHOP-02 · S2 · 商店货架提示的价格行文字和颜色不对
- **原版**：货架物品 `m_SellCost=FALSE`，提示框在「摆摊标价」之后、「需要性别」之前画一行白色（`Color[0]`）文字。NPC 商店写「买入价格 %d」，藏珍阁（`m_GoldCost`）写「买入价格 %d元宝」（B/KmItem.cpp:459-466）。
- **重制版**：未提交的改动刚加了这一行（core/shop/projection.rs:71-75），文字是「价格 8000 金钱」和「价格 N 元宝」，颜色是黄色（core/item_hint/head.rs:89-99），测试 `ui/shop/tests.rs` 新增的断言也按「价格 8000 金钱」写。
- **修复**：改 head.rs:89-99：`ItemGold` 时写 `tr!("买入价格 {}元宝")`（没有空格），否则写 `tr!("买入价格 {}")`，颜色 `HintTone::White`；测试断言同步改。

**状态：已修复（4d8c08301）**：白色「买入价格 N」/「买入价格 N元宝」。

### SHOP-03 · S2 · 背包、仓库、交易栏和摊位里的物品提示缺「卖出价格」行
- **原版**：服务端下发的每件物品都有 `m_SellCost=TRUE`（B/KmItem.cpp:257；拆分时 C/Equip.cpp:526）。提示框按下面的规则显示（B/KmItem.cpp:443-457）：
  - 未鉴定：「卖出价格 %d」，值为 `(m_Cost/4)<<m_Class`，不乘数量；
  - 已鉴定且数量大于 1：「卖出价格 %d×%d」，值为 `(m_Cost/2)<<m_Class` 乘数量；
  - 其他：「卖出价格 %d」，值为 `(m_Cost/2)<<m_Class`。

  这个价格不扣耐久，也不按红名折算。玩家靠这一行判断东西卖给 NPC 能拿多少钱。
- **重制版**：`ItemTooltip` 只有 `sale_price`（摆摊标价）和 `shop_price`（core/view/item_tooltip.rs:29-33），没有卖出价格字段；head.rs 也没有这一行。整个仓库只在一处出现「卖出价格」，就是摆摊标价的拒绝文案（core/action_feedback/wording/commerce.rs:19）。
- **修复**：在 `item_tooltip_for_instance`（core/view.rs:237 起）里，按物品定义的 `base_price`、实例的 `item_class`、`unidentified` 和 `qty` 算出 `sell_price`。货架物品（`item_definition_tooltip`）不算。然后在 head.rs 的 `shop_price` 分支位置按上面三种格式输出白色行。原版是二选一，`m_SellCost` 为真时显示卖出价，否则显示买入价。

**状态：已修复（4d8c08301）**：拥有的物品按 `m_Cost`（目录 `source_cost`）显示白色卖出价格，三种格式同原版；货架物品不显示。

### SHOP-04 · S2 · 商店、仓库和卖出的失败原因都不显示
- **原版**：失败都有提示。
  - 客户端先查：「你没有足够的钱购买这件物品」（C/Shop.cpp:23）、「你没有足够的元宝购买物品」（C/ItemShop.cpp:24）、「购买数量最少1，最多100」（C/ItemShop.cpp:18）、「此物品不可出售！」（C/Shop.cpp:220）、「回城后才能出售！」（C/Shop.cpp:225）。
  - 服务端再发：「金钱不足」「商店不出售此物品」「藏珍阁物品不能卖出」「认主绑定物品不能卖出」等（S/GameMain.cpp:2816-2828, 2871-2914, 18636-18665）。
- **重制版**：客户端不做这些预检（core/shop/purchase.rs:97-151；core/reduce.rs:980-1004），全靠服务端的 `ShopResult{ok:false, reason}`。但 `ShopResult` 进入客户端后只更新金钱（wire/src/decode.rs:5691-5699；web 端 client/src/platform/web/mod.rs:312-321；native 端 client/src/platform/native/inbound/events.rs 落入 `other => world::apply`），没有任何地方把 reason 写进聊天或系统日志。`ShopView.last_result` 也只有测试观测（client/src/game_render/mod.rs:1020）读取。只有 `ActionResult` 的拒绝会经 `record_rejection` 进日志（decode.rs:5988-6003）。结果是：钱不够时点「确定」没有任何反应；卖出被拒时，物品只是悄悄回到背包。`commerce.rs` 里写好的中文文案在主客户端从未显示。
- **修复**：在 decode.rs 的 `S2cKind::ShopResult` 分支里，当 `!ok && !reason.is_empty()` 时调用一个不需要 actor_id 的 `action_feedback::record_local_rejection(world, reason)`（复用 `record_rejection` 的去重和 1000 行截断）。另外，可以按原版补客户端预检：购买前比较 `char.gold` 与 `unit_price×数量`（藏珍阁比较 `item_gold`），文案按原版。

**状态：已修复（c080da004）**：服务端拒绝原因全部显示；客户端购买前的金钱预检未做（core/shop 不在本次改动范围内）

### SHOP-05 · S2 · 交易和摆摊的失败原因、系统提示都不显示
- **原版**：
  - 交易：「20级以下不能交易」（C/Trade.cpp:35）、「物品已经加锁」（42）、「交易栏已经锁定」（174）、「此物品不可交易」（183）、「双方锁定之后才能交易」（289）；服务端「%s拒绝与你交易」（S/GameMain.cpp:11698）、「对方正在交易中」（3988）、「你的PK值超过20无法交易」等（4040-4105）。
  - 摆摊：「摆摊位置距离NPC太近」「摆摊位置距离其他玩家太近」「20级以下不能摆摊」「当前PK模式不能摆摊」「红名角色不能摆摊」「在坐骑上不能摆摊」（C/SaleItem.cpp:57-96）、「摆摊标价不能低于卖出价格」（21）、「物品已经加锁」（194）；服务端「你的仙币不足，无法进行摆摊」（S/GameMain.cpp:12216）、「对方已经停止摆摊」「物品价格已经改变」「您的仙币不足」（11070-11134）。
- **重制版**：这些判断都移到了服务端，结果放在 `TradeState.reason` 或 `VendingResult.reason` 里发回。
  - `TradeView.reason` 在 core/view.rs:1256 组装了，但交易窗口 ui/trade/view.rs 从不画它。
  - `vending.last_result` 在 ui/ 下没有任何读取（只有测试观测 client/src/game_render/mod.rs:1319）。
  - 摆摊费用不足时，服务端只发 `vending_result(..., "insufficient-stall-fee")`（srv/session.rs:4214-4232），玩家只会看到自己突然站起来。
  - 对方拒绝交易时服务端发 `terminal_message(..., "declined")`（srv/session.rs:8622-8634），客户端不显示，文案表里也没有 `declined`。
- **修复**：同 SHOP-04。`TradeState` 和 `VendingResult` 收到非空 reason 时推系统日志。`declined` 要带上拒绝者的名字，文案「%s拒绝与你交易」。

**状态：已修复（c080da004）**

### SHOP-06 · S2 · 交易要双方都按「交易」才成交；原版一方按下即成交
- **原版**：双方都锁定后，任意一方按「交易」，服务端 `RecvTradeOk` 立即完成交换（C/Trade.cpp:285-297；S/GameMain.cpp:4032-4212）。原版没有“确认”这个状态。
- **重制版**：`TradeCommand::Confirm` 只把自己的 `confirmed` 设为真，要对方也已确认才成交（srv/session.rs:8837-8845）；`exchange` 要求 `left.confirmed && right.confirmed`（srv/direct_trade.rs:428-435）。否则返回 `trade-not-confirmed`，文案「双方确认之后才能交易」不是原版文字（commerce.rs:48），而且按 SHOP-05 也不会显示。玩家按了「交易」没反应，对方也不知道要再按一次。
- **修复**：按原版处理，即在 `Confirm` 里双方 `locked` 就直接 `finalize = true`。若想保留双确认，需要用户决定，并在界面上显示对方是否已确认。

**状态：不修（决定：保留双方确认的交易流程，防止误成交）**

### SHOP-07 · S1 · “不可买卖”（FLAG_SALE）物品能卖给 NPC，0 金币并被销毁
- **原版**：客户端在 `SaleItem` 里判断 `m_Flag & FLAG_SALE` 或 `m_Master`，满足就提示「此物品不可出售！」并阻止出售（C/Shop.cpp:218-222）。服务端只查 `FLAG_TRADE`（S/GameMain.cpp:2824）。`Usr/GameServer/Data/ItemList.txt` 中只带 FLAG_SALE、不带 FLAG_TRADE 的非任务物品有 3 个：**善缘果、七宝神仙图、五行诀**，价格都是 0。
- **重制版**：`shop::sell` 只查 `cash_shop`、`bound` 和 `can_trade`（srv/shop.rs:652-660），没有查已有的 `behavior.can_player_sell`（srv/items.rs:153）。客户端也没有预检。上面 3 件物品卖出后 `proceeds=0`，物品被删除（srv/shop.rs:681-692）。
- **修复**：在 srv/shop.rs `sell` 的 `can_trade` 判断前加 `if !definition.behavior.can_player_sell { return Err(ShopError("item-not-sellable")) }`，并在 commerce.rs 加文案 `"item-not-sellable" => "此物品不可出售！"`。

**状态：已修复（c080da004）**

### SHOP-08 · S2 · 藏珍阁货架提示显示的是物品模板，不是实际售出的那件
- **原版**：`KmItemShop::LoadItem` 从 `shopitem.txt` 读出 类别、品质、五行、认主、属性、有效期，写进每个货架物品（C/ItemShop.cpp:155-181；服务端可用 `NM_SHOP_ITEM` 更新，193-218）。所以提示框显示的是实际售出的那件：名称颜色按类别，「品质类别 X品Y」，属性按 `(Class*5+Quality)` 提升，五行属性，「已经认主」，「有效期至 YYYY-MM-DD」（今天加有效期天数）。服务端发货也用同一组值（S/GameMain.cpp:18676-18693）。
- **重制版**：`ShopItemView` 只有价格、货币、库存、坐标和 `configured_quantity`（srv/shop.rs:268-282）。货架提示由 `item_definition_tooltip` 用默认实例生成（core/view.rs:172-186；core/shop/projection.rs:71）。结果：灵风（类别 3、品质 4）这类商品显示的是凡器下品的基础属性，没有认主，也没有有效期。服务端实际发货是对的（srv/shop.rs:520-560）。
- **修复**：在 `ShopItemView` 和 FlatBuffers 的 ShopItem 表上加 `item_class/quality/wu_xing/bound/appearance_flags/expiry_days`，取自 `CashItemDefinition`。projection 用这些字段构造 `ItemInstance`，`expires_at_day = today + expiry_days`，不再用 `item_definition_tooltip`。

**状态：已修复（4d8c08301）**：ShopEntry 追加字段，服务端用与发货相同的 `apply_cash_attributes` 计算；客户端按该实例和配置数量生成提示。

### SHOP-09 · S3 · 商店货架提示缺「耐久度 N/N」
- **原版**：`KmItem::Load` 设 `m_Wear = m_WearMax`（B/KmItem.cpp:56），货架上的装备会显示「耐久度 N/N」（B/KmItem.cpp:575-584）。
- **重制版**：`item_definition_tooltip` 的默认实例 `wear_max=0`（core/view.rs:176-184），body.rs:38 的耐久行因此不画。那里的注释写着「carry no … wear」，与原版不符。
- **修复**：在 `item_definition_tooltip` 里把实例的 `wear` 和 `wear_max` 都设为定义的耐久上限。

**状态：已修复（7d1cd2160）**

### SHOP-10 · S3 · 卖出或放上摊位被拒时，文案用错了场景
- **原版**：卖藏珍阁物品是「藏珍阁物品不能卖出」，卖认主物品是「认主绑定物品不能卖出」（S/GameMain.cpp:2816, 2821）；客户端提示是「此物品不可出售！」。把不可交易或认主物品放上摊位是「此物品不可交易」（C/SaleItem.cpp:205-208）。
- **重制版**：卖出时的 `cash-shop-item` 会显示购买时的文案「此物品只能用元宝购买」（commerce.rs:7）。卖出或放上摊位时的 `bound-item` 会显示丢弃时的文案「此物品不可丢弃，可使用生活技能进行销毁。」（wording/items.rs:8；来源 srv/shop.rs:655-657、srv/inventory.rs:357-359）。
- **修复**：服务端按场景用不同的原因码，例如 `sell-cash-shop-item`、`sell-bound-item`、`sale-bound-item`，客户端分别配原版文案。

**状态：已修复（7d1cd2160）**

### SHOP-11 · S3 · 仓库存钱、取钱输入框的提示文字不同
- **原版**：「输入存钱数量：」「输入取钱数量：」，最多输入 8 位（C/Store.cpp:145, 150）。
- **重制版**：「输入存入金钱数量：」「输入取出金钱数量：」（core/reduce.rs:565-566），最多保留 18 位（reduce.rs:826）。
- **修复**：改 reduce.rs:565-566 的文字，位数限制改为 8。

**状态：已修复（7d1cd2160）**

### SHOP-12 · S3 · 交易邀请文字不同
- **原版**：「%s希望和你进行交易，同意吗？」（C/Trade.cpp:322）。
- **重制版**：「{requester_name}请求与你交易，同意吗？」（ui/guild/model.rs:62）。
- **修复**：改 ui/guild/model.rs:62。

**状态：已修复（7d1cd2160）**

### SHOP-13 · S3 · 摆摊标价输入框的提示文字不同
- **原版**：「摆摊标价（单价）：」，最多 8 位（C/SaleItem.cpp:198）。
- **重制版**：「输入物品单价：」（core/reduce.rs:1063）。
- **修复**：改 reduce.rs:1063。

**状态：已修复（7d1cd2160）**

### SHOP-14 · S3 · 摊主收不到「某某购买了N个某物」
- **原版**：成交后服务端把买家名字放进 `NM_BUY_SALE_ITEM` 发给摊主（S/GameMain.cpp:11176-11178），摊主客户端写系统日志「%s购买了%d个%s」（C/SaleItem.cpp:261-263）。
- **重制版**：摊主只收到 `vending_result(Buy, ok)` 和库存帧（srv/session.rs:6361-6375），里面没有买家名字，客户端也不显示。
- **修复**：在 VendingResult 里加 `buyer_name`。客户端在 decode 时判断：卖方收到 `ok && command==Buy` 就推这条日志。

**状态：已修复（7d1cd2160）**

### SHOP-15 · S3 · 交易输入的金钱超过身上的钱时被拒，原版会自动改成全部
- **原版**：输入值大于身上的金钱时，改成身上的全部金钱（C/Trade.cpp:19-22）。
- **重制版**：客户端原样发送（core/reduce.rs:762-765），服务端返回 `insufficient-trade-gold`（srv/session.rs:8807-8809），而且按 SHOP-05 不会显示。
- **修复**：在 reduce.rs 的 TradeGoldInput 分支里先 `gold.min(world.char.gold)`。reduce 拿不到 world 的话，就在打开输入框时把可用金额存进 Modal，做法同 StoreGoldInput。

**状态：已修复（c080da004）**

### SHOP-16 · S3 · 不开商店也能从右键菜单「出售」
- **原版**：`ItemMenu` 第 5 项「出售」要求商店窗口已打开，否则提示「商店买卖时才可出售」（C/ItemMenu.cpp:98-103）。
- **重制版**：只要背包里有这件物品就发 `InventoryItem::Sell`（core/reduce.rs:306-327），服务端走助手用的 `sell_inventory`，只检查是否在城里（srv/shop/inventory_sale.rs:5-22）。
- **修复**：在 reduce.rs:307 判断 `model.is_open(WindowId::Shop)` 且当前是普通商店，否则弹提示「商店买卖时才可出售」。

**状态：已修复（c080da004）**

### SHOP-17 · S3 · 拾取别人的物品时提示不同
- **原版**：物品不属于自己时提示「不能拾取别人的物品」（S/GameMain.cpp:3062, 3070）；距离超过 200 不提示（3052-3054）。
- **重制版**：这两种情况 `pickup_item` 都返回 None（srv/world.rs:1099-1105），统一显示「无法拾取该物品」（wording/world.rs:36）。
- **修复**：`pickup_item` 区分两种情况：归属不符返回 `pickup-not-owner`，文案用原版那句；距离太远返回不提示的原因码。

**状态：已修复（7d1cd2160）**

### SHOP-18 · S3 · 骑坐骑时摆摊的提示，以及摆摊条件的检查顺序
- **原版**：没有执照时先查离 NPC、离玩家是否太近，再查等级、PK、红名、坐骑（C/SaleItem.cpp:38-98）。坐骑的提示是「在坐骑上不能摆摊」。
- **重制版**：顺序是死亡、等级、PK、红名、坐骑，最后才查距离（srv/vending.rs:134-160）。`mounted` 显示通用文案「坐骑状态不能执行此操作」（wording/combat.rs:24）。
- **修复**：`vending::start` 按原版顺序检查，坐骑的原因码改为 `vending-mounted`，配原版文案。

**状态：已修复（7fffbb8f7）**

后续规则调整：开摊时只检查同地图其他玩家的距离，持有效摆摊执照可豁免。NPC、宠物和召唤物均不阻止开摊。

### SHOP-19 · S3 · 看摊购买时钱不够的提示，以及不到 10 级的提示
- **原版**：客户端先查钱，不够时提示「你没有足够的仙币购买这件物品」（C/BuyItem.cpp:22-24, 40-42），10 级以下提示「十级以下不能摆摊交易」（104-108）；服务端还有「您的仙币不足」（S/GameMain.cpp:11134）。
- **重制版**：客户端不预检（core/reduce.rs:1068-1096），服务端返回 `insufficient-gold`，对应文案「金钱不足」（commerce.rs:12），而且不显示（SHOP-05）；不到 20 级统一提示「自己不到20级无法摆摊交易」。
- **修复**：VendingBuyRequested 时先比较 `char.gold` 和 `单价×数量`，钱不够就用原版文案；10 级以下另给文案；摆摊购买的 `insufficient-gold` 单独用一个原因码。

**状态：已修复（7d1cd2160）**

### SHOP-20 · S4 · 货架单价按红名倍率显示，原版显示原价
- **原版**：提示框和客户端的钱数预检都用 ItemList 原价 `m_Cost`（B/KmItem.cpp:464；C/Shop.cpp:21），服务端扣钱时才乘 `PkBuyItemCost`（S/GameMain.cpp:2897-2899）。
- **重制版**：`ShopCatalogue::list` 下发的是已经乘过倍率的单价（srv/shop.rs:259-266）。
- **修复**：需要用户决定。按原版就下发原价；重制版的显示信息更准确。
- **状态：已修复（ea56749e9）**

### SHOP-21 · S4 · 购买数量输入空、0 或格式不对时不处理，原版按 1 处理
- **原版**：NPC 商店输入小于 1 时按 1 买，大于 100 时按 100 买（C/Shop.cpp:15-19）。
- **重制版**：输入框保持打开、不发送（core/shop/purchase.rs:124-149）。上限改为 10000 是用户已确认的有意改动。
- **修复**：空或 0 按 1 处理，其余保持现状。
- **状态：已修复（ea56749e9）**

### SHOP-22 · S4 · 「卖出物品确认」选项（原版缺陷，n/a，但重制版已改动）
- **原版**：选项会保存（B/KmOption.cpp:54；C/Option.cpp:120），但出售流程从不读取它，所以出售从不确认（C/Shop.cpp:216-232）。
- **重制版**：打开选项后会弹「确定出售该物品？」或「确定出售【X】？」（core/reduce.rs:993-999, 317-323）。
- **说明**：这属于原版缺陷被修了。按用户规则（不复制也不修复原版缺陷），建议记录为有意改动，或改回不读取此选项。

**状态：不修（原版缺陷，不照搬）**


### SHOP-23 · S4 · 交易相关音效全部缺失
- **原版**：卖出播放 `\sound\物件\金钱.wav`（C/Shop.cpp:231）；鉴定、修理播放 `鉴定.wav`、`修理.wav`（C/Shop.cpp:52, 59；C/Equip.cpp:261-270）；金钱增加或存钱播放 `拿起.wav`（C/GameMain.cpp:2575, 2595）；金子图标播放 `金子.wav`。
- **重制版**：client/ 下没有任何 `物件` 音效的引用。
- **修复**：在 client 的音效模块里，按上述事件播放对应文件。

**状态：不修（功能缺口（交易音效））**


### SHOP-24 · S4 · 鉴定、修理的预检和提示与原版不同
- **原版**：客户端只在物品确实需要时才发命令，否则不做任何事（C/Equip.cpp:256-272）。单件修理钱不够时服务端也不提示（S/GameMain.cpp:13094-13147）；单件鉴定钱不够时提示「金钱不足」（13064）。摆摊中也可以修理。
- **重制版**：总会发送命令，不需要时提示「您的物品无需鉴定」或「您的物品无需修理」（wording/items.rs:33-34；srv/item_services.rs:165-172）；单件修理钱不够也提示「金钱不足」；摆摊中返回 `invalid-state`（srv/item_services.rs:104-106）。
- **修复**：在 ui/inventory/view.rs:274-286 先判断物品状态（已鉴定或耐久已满就不发）；去掉 `on_sale` 拒绝。

**状态：已修复（7fffbb8f7）**

### SHOP-25 · S4 · 单件修理已损坏的装备（原版缺陷，n/a）
- **原版**：`RepairItem` 修好装备栏物品后先 `return`，`SendSpcState` 被跳过（S/GameMain.cpp:13114-13125）。这是原版缺陷。
- **重制版**：会重算属性并下发（srv/item_services.rs:157, 175-177）。
- **说明**：原版缺陷被修了，记录在案，不需要改动。

**状态：不修（原版缺陷，不照搬）**


### SHOP-26 · S4 · 交易距离限制和备份时段限制
- **原版**：成交时只检查两人在同一地图，提示「地图不同无法交易」（S/GameMain.cpp:4097）。每天 4:30–5:30 的备份时段禁止交易和摆摊购买，提示「此时间暂时禁止交易」（4046, 11036）。
- **重制版**：请求和成交都要求在视野范围内（1024×768），提示「对方距离太远，无法交易」（srv/direct_trade.rs:427, 498-502）。没有备份时段限制，但重制版也没有回档备份，所以这一条 n/a。
- **修复**：可选。改成只检查同一地图，文案用原版。
- **状态：已修复（ea56749e9；成交只查同地图并用原版文案，请求仍按视野范围；备份时段 n/a）**

### SHOP-27 · S4 · 藏珍阁里拿着物品点货架会触发出售
- **原版**：手上拿着物品时，点藏珍阁货架没有任何反应，物品留在鼠标上（C/ItemShop.cpp:124-126）。
- **重制版**：会发出售请求（ui/shop/items/view.rs:37-39, 59-60），同时清掉鼠标上的物品（core/reduce.rs:1000-1003）。服务端拒绝（`normal-shop-required`）后，物品回到背包，没有提示。
- **修复**：在 items/view.rs 里，`shop.kind == Cash` 时不调用 `sell_carried`。
- **状态：已修复（ea56749e9）**

### SHOP-28 · S4 · 只能卖从背包拿起的物品
- **原版**：服务端先在 `m_PickItem` 里找要卖的物品（S/GameMain.cpp:2807-2811），所以从装备栏、快捷栏拿起的物品也能卖。
- **重制版**：`carried_bag_item` 只认背包来源（core/shop/projection.rs:101-110）。
- **修复**：可选，扩大 `carried_bag_item` 认可的来源。
- **状态：不修（功能缺口：SellItem 只带背包格，卖装备栏/快捷栏物品需扩展协议来源容器和服务端卸装逻辑）**

### SHOP-29 · S3 · Web 伴侣端商店失败提示显示原始英文码
- **重制版**：web-facade 收到 `ShopResult` 时直接 `notice(result.reason.clone())`（client/crates/web-facade/src/game/receive.rs:68-77），没有经过 `action_feedback::rejection_message`，玩家会看到 `insufficient-gold` 这样的英文码。
- **修复**：改为 `notice(xlqy_core::action_feedback::rejection_message(&result.reason))`。

**状态：已修复（c080da004）**

### SHOP-30 · S4 · 藏珍阁没有「领取元宝」按钮（有意改动）
- **原版**：按钮在 C/ItemShop.cpp:84-87，点后输入数量，最少 100 个，服务端每次最多 60000 个（S/GameMain.cpp:18523-18550）。
- **重制版**：没有充值账户，按钮不画，已在代码里说明（ui/shop/cash.rs:9-11）。
- **说明**：n/a，有意改动，记录在案。

**状态：不修（有意改动）**


### SHOP-31 · S4 · 摆摊费用的扣费时刻不同
- **原版**：按上线时长 `m_OnlineTime % 60 == 0` 扣费，与何时开始摆摊无关（S/GameMain.cpp:12187, 12206-12219）。
- **重制版**：从开始摆摊起每满 60 秒扣一次（srv/vending.rs:359-370）。第一次扣费的时间会相差最多 59 秒，费用都是每分钟 2 仙币。
- **修复**：可选。
- **状态：已修复（ea56749e9）**

### SHOP-32 · S4 · 摆摊广告的编辑方式和买家窗口内容
- **原版**：广告是窗口里的输入框，默认「物美价廉」，最多 16 字，按回车提交（C/SaleItem.cpp:143-150, 236-279）。买家窗口没有广告行，只有「留言」和关闭（C/BuyItem.cpp:64-80）。
- **重制版**：点击广告后弹出「输入摆摊广告：」输入框（core/reduce.rs:1035-1041），买家窗口也显示卖家的广告（ui/vending/mod.rs:212-229）。
- **修复**：可选。

---

**状态：不修（功能缺口（摆摊广告编辑））**

## 三、核对一致、无需修改（摘要）

- **NPC 商店**：窗口与按钮坐标（ui/shop/layout.rs 全文，相对 y+18）；四个服务按钮的文字；哪些物品弹数量框、哪些弹「确定要购买这件物品吗？」（core/shop/projection.rs:137-147 对应 `>= ITEM_MATERIAL`）；藏珍阁 `> ITEM_PET`（含宝石）弹数量框，文字「输入购买数量：」与「输入物品数量：」。
- **价格公式**：买价 `价格×数量×PkBuyItemCost`；卖价 `价格×数量/(未鉴定且<食物 ? 4 : 2)`，再按耐久折算、红名相除，最后 `<<类别`（srv/shop.rs:603-620）；鉴定单件 `/4`、全部 `/2`，再 `<<类别`、乘红名倍率（srv/item_services.rs:21-35，原版两者不一致，已照抄）；修理公式（srv/item_services.rs:37-56）。商店物品无五行、未绑定、已鉴定（srv/shop.rs:470-481）。
- **城外卖出**：「回城卖出物品」限制（srv/session.rs:2903-2906；srv/shop/inventory_sale.rs）；买卖 1 秒间隔，被拒也计时（srv/shop.rs:448-451, 627-630）。
- **藏珍阁**：元宝余额显示（ui/shop/cash.rs）；购买后执行「购买道具奖励」脚本（srv/session.rs:18893-18901）；宠物不设有效期；`m_IbFlag` 标记。
- **仓库**：存取金额超过可用时取可用值（srv/shop.rs:700-735）；64 格（shared models.rs:1694）；窗口坐标。
- **交易**：窗口坐标、文字「无」「未锁定」「已锁定」「锁定」「解锁」「交易」「取消」，24 格；任何一方改物品或金钱都会解除对方锁定；PK 值超过 20 双方都不能交易；装备锁；认主、任务、过期物品不能交易；收到的物品放进背包，背包满时放进交易栏；金币上限 21 亿；收到的藏珍阁物品带标记；关闭窗口即取消交易；屏蔽名单生效。
- **摆摊**：20 级门槛、PK 模式、红名 ≥3、坐骑、与其他玩家横向距离 ≤128 且纵向距离 ≤64 时不能开摊（持有效执照时不查）；标价下限为价格/2，上限 8 位；标价 0 表示下架；拿出摊位时清零标价；买方 PK 值超过 20 不能买，双方都要 20 级以上；价格变动后拒绝；数量上下限；部分购买保留有效期；每分钟 2 仙币，持执照免费，钱不够自动收摊；留言最多 20 条。
- **地面物品**：拾取距离 `sqrt(dx²+4dy²)` 小于 201；保护 30 秒，消失 90 秒；组队自由拾取；死亡后不能拾取。
- **FallItem**：client/src/game_render/weather/model.rs 逐句对应 C/FallItem.cpp，包括每个粒子各自对 m_Timer 减一的原版写法。

## 四、未能核实

1. **实际画面**：按用户规则不截屏，也不操作用户电脑，以上全部来自代码阅读，未在游戏内看过提示框和日志。
2. **native 桌面端打开商店窗口**：`shop_windows::receive` 只在 `wasm32` 和测试中编译（client/src/platform/shop_windows/mod.rs）。桌面版走 Electron + WASM，所以以 web 路径为准；native 端收到 `ShopList` 后由谁打开窗口没有追到。
3. **重新登录后恢复摆摊状态**：原版 `SendSpcSaleAd` 登录时会恢复（S/GameMain.cpp:7040-7046）。重制版 `on_sale` 有多处重置为 false（srv/db.rs:1998 等），是否持久化没有追到。
4. **Web 伴侣端**（web-companion/src/ui/items/ShopModal.tsx）：只看了价格显示和 SHOP-29，没有逐项审计。
5. **藏珍阁货架的「数量 N」行**：原版 `m_Num` 取自 shopitem「数量」。重制版图标显示 `configured_quantity`，但提示框的 qty 固定为 1（core/view.rs:180），是否显示「数量」行没有实测。
6. **加物品时的锁定**：原版往交易栏加物品时，服务端不解除对方锁定（只在拿出物品和改金钱时解除，S/GameMain.cpp:2998-3005, 3113-3118, 4029），解除只发生在本方客户端显示上。重制版服务端直接解除。两者对玩家的效果基本一致，按“原版怪异行为，n/a”处理，没有单列。
