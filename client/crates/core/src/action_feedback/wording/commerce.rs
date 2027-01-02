//! NPC shop, player vending and direct trade reasons (server shop.rs,
//! vending.rs, direct_trade.rs and their session handlers).

pub(super) fn lookup(reason: &str) -> Option<&'static str> {
    Some(match reason {
        // GameServer GameMain.cpp NPC shop purchase (2871-2912).
        "cash-shop-item" => crate::tr!("此物品只能用元宝购买"),
        "item-not-in-shop" => crate::tr!("商店不存在此物品"),
        "item-unavailable" | "item-not-for-sale" => crate::tr!("商店不出售此物品"),
        "item-has-no-price" => crate::tr!("此物品没有价格"),
        "invalid-quantity" => crate::tr!("数量不足"),
        "insufficient-gold" => crate::tr!("金钱不足"),
        // GameServer GameMain.cpp:2816 / 2821, selling to an NPC shop.
        "sell-cash-shop-item" => crate::tr!("藏珍阁物品不能卖出"),
        "sell-bound-item" => crate::tr!("认主绑定物品不能卖出"),
        // GameClient SaleItem.cpp:205-208, placing an item on a stall.
        "sale-bound-item" => crate::tr!("此物品不可交易"),
        // GameServer GameMain.cpp:11134, buying from a stall.
        "vending-insufficient-gold" => crate::tr!("您的钱不足"),
        // GameServer GameMain.cpp:18648 / 18662, cash shop.
        "cash-item-not-for-sale" => crate::tr!("物品没有出售"),
        "insufficient-item-gold" => crate::tr!("元宝数量不足"),
        // GameClient Shop.cpp:220 (FLAG_SALE).
        "item-not-sellable" => crate::tr!("此物品不可出售！"),
        // GameClient Shop.cpp:225.
        "normal-shop-disabled-outside-city" => crate::tr!("回城后才能出售！"),
        // GameClient SaleItem.cpp:21-96, opening a stall.
        "price-below-source-minimum" => crate::tr!("摆摊标价不能低于卖出价格"),
        "too-close-to-npc" => crate::tr!("摆摊位置距离NPC太近"),
        "too-close-to-player" => crate::tr!("摆摊位置距离其他玩家太近"),
        "level-too-low" => crate::tr!("20级以下不能摆摊"),
        "pk-mode" => crate::tr!("当前PK模式不能摆摊"),
        "red-name" => crate::tr!("红名角色不能摆摊"),
        "vending-mounted" => crate::tr!("在坐骑上不能摆摊"),
        // GameServer GameMain.cpp:10962 / 12216.
        "insufficient-stall-fee" => crate::tr!("你的钱不足，无法摆摊"),
        // GameServer GameMain.cpp buying from a stall (11042-11122).
        "buyer-level-too-low" => crate::tr!("自己不到20级无法摆摊交易"),
        "seller-level-too-low" => crate::tr!("对方不到20级无法摆摊交易"),
        "buyer-honor-too-high" => crate::tr!("你PK值超过20无法摆摊交易"),
        "seller-not-vending" => crate::tr!("对方已经停止摆摊"),
        "price-changed" => crate::tr!("物品价格已经改变"),
        "task-item" => crate::tr!("任务物品不能交易"),
        "expired-item" => crate::tr!("过期物品不能交易"),
        "quantity-too-small" => crate::tr!("购买数量太少"),
        "quantity-too-large" => crate::tr!("购买数量太多"),
        // GameClient Trade.cpp:35-289, trade window.
        "trade-level-too-low" => crate::tr!("20级以下不能交易"),
        "item-locked" => crate::tr!("物品已经加锁"),
        "trade-side-locked" => crate::tr!("交易栏已经锁定"),
        "item-cannot-be-traded" => crate::tr!("此物品不可交易"),
        "trade-not-locked" => crate::tr!("双方锁定之后才能交易"),
        // GameServer GameMain.cpp trade checks (3988-4087).
        "trade-player-busy" => crate::tr!("对方正在交易中"),
        "trade-locked" => crate::tr!("做完规定天数的每日任务后才能交易"),
        "partner-trade-locked" => crate::tr!("对方是新角色，还不能交易"),
        "red-trade-locked" => crate::tr!("红名期间禁止交易、摆摊或买摊"),
        "red-name-no-shop" => crate::tr!("红名期间禁止在商店购买物品"),
        "partner-red-trade-locked" => crate::tr!("对方处于红名状态，无法交易"),
        "same-ip-trade-locked" => crate::tr!("同IP账号之间禁止交易"),
        "feud-locked" => crate::tr!("仇杀锁定期间禁止此操作"),
        "red-locked" => crate::tr!("红名期间禁止此操作"),
        "same-ip-pickup-blocked" => crate::tr!("同IP账号禁止拾取红名掉落物品"),
        "item-retired" => crate::tr!("该道具已停用"),
        "trade-honor-too-high" => crate::tr!("你的PK值超过20无法交易"),
        "partner-honor-too-high" => crate::tr!("对方PK值超过20无法交易"),
        "item-lock-active" => crate::tr!("自己的装备已经加锁"),
        "trade-not-confirmed" => crate::tr!("双方确认之后才能交易"),
        "trade-partner-moved" | "trade-target-too-far" => crate::tr!("对方距离太远，无法交易"),
        "trade-map-different" => crate::tr!("地图不同无法交易"),
        "trade-target-unavailable" | "partner-unavailable" => crate::tr!("对方不在线或无法交易"),
        "partner-disconnected" => crate::tr!("对方已经离线，交易取消"),
        "cannot-trade-with-self" => crate::tr!("不能和自己交易"),
        "vending-player-cannot-trade" | "buyer-is-vending" => crate::tr!("摆摊时不能交易"),
        "trade-request-pending" => crate::tr!("已经发出交易请求，请等待对方回应"),
        "trade-invitation-missing" | "trade-invitation-mismatch" => crate::tr!("交易邀请已经失效"),
        "trade-active" => crate::tr!("你正在交易中"),
        "trade-commit-in-progress" => crate::tr!("交易正在进行，请稍候"),
        "concurrent-trade-update" => crate::tr!("交易内容已经改变，请重新确认"),
        "duplicate-offer-item" => crate::tr!("此物品已经放入交易栏"),
        "offered-item-changed" => crate::tr!("交易物品已经改变"),
        "trade-offer-slot-out-of-range" | "trade-offer-slot-occupied" => crate::tr!("交易栏位置无效"),
        "trade-offer-slot-empty" | "trade-bag-slot-empty" => crate::tr!("该位置没有物品"),
        "trade-list-full" => crate::tr!("交易栏已满"),
        "trade-gold-too-large" | "insufficient-trade-gold" => crate::tr!("交易金钱不足"),
        "partner-inventory-full" => crate::tr!("对方的物品栏已满"),
        "trade-identity-mismatch"
        | "trade-session-missing"
        | "trade-session-mismatch"
        | "trade-session-not-ready"
        | "trade-partner-mismatch"
        | "invalid-trade-command" => crate::tr!("交易已经失效"),
        "unknown-shop" | "invalid-shop-kind" | "invalid-shop-npc" => crate::tr!("商店不存在"),
        "shop-npc-required" | "shop-not-bound-to-npc" | "normal-shop-required" => {
            crate::tr!("请在商店NPC处进行买卖")
        }
        "not-assistant-shop" => crate::tr!("此商店不能由仙侣助手使用"),
        "invalid-cash-menu-request" => crate::tr!("藏珍阁请求无效"),
        "shop-cooldown" => crate::tr!("买卖过于频繁，请稍后再试"),
        "price-overflow" | "invalid-total-price" => crate::tr!("物品价格异常"),
        "invalid-amount" => crate::tr!("金额无效"),
        "cannot-buy-own-item" => crate::tr!("不能购买自己的物品"),
        "seller-out-of-range" => crate::tr!("距离摊位太远"),
        "seller-unavailable" => crate::tr!("摊主不在线"),
        "listing-not-found" => crate::tr!("该物品已经售出"),
        "empty-sale-slot" | "invalid-sale-slot" => crate::tr!("该位置没有可摆摊的物品"),
        "price-too-high" => crate::tr!("物品标价太高"),
        "concurrent-vending-update" => crate::tr!("摊位内容已经改变，请重新选择"),
        "empty-advertisement" => crate::tr!("摆摊广告不能为空"),
        "advertisement-too-long" => crate::tr!("摆摊广告太长"),
        "invalid-advertisement" => crate::tr!("摆摊广告不合法"),
        "empty-vending-word" => crate::tr!("留言不能为空"),
        "vending-word-too-long" => crate::tr!("留言太长"),
        "invalid-vending-word" => crate::tr!("留言不合法"),
        "vending-word-not-found" => crate::tr!("留言不存在"),
        "vending-word-owner-only" => crate::tr!("只有摊主才能管理留言"),
        "missing-vending-word-author" => crate::tr!("留言缺少作者"),
        "invalid-vending-command" | "invalid-vending-word-command" => crate::tr!("无效的摆摊操作"),
        "v3-stalled-equip-must-reclaim-to-bag" => crate::tr!("请先将摊位中的该装备取回背包后再操作"),
        "on-sale" => crate::tr!("摆摊状态下无法执行此操作"),
        "cash-shop-disabled-in-v3" => crate::tr!("当前版本已关闭元宝商城"),
        "item-delisted-in-v3" => crate::tr!("该物品已下架"),
        _ => return None,
    })
}
