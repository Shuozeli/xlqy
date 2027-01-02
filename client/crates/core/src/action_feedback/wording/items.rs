//! Inventory, equipment, item use and item command reasons (server
//! inventory.rs, equipment.rs, item_commands.rs, item_services.rs).

pub(super) fn lookup(reason: &str) -> Option<&'static str> {
    Some(match reason {
        // GameClient KmEquip::DropItem refusals (Equip.cpp:377, 384).
        "item-lock" => crate::tr!("物品装备已经加锁，无法销毁。"),
        "item-cannot-be-discarded" | "class-item" => {
            crate::tr!("此物品不可丢弃，可在背包物品菜单选择销毁。")
        }
        "bound-item" => {
            crate::tr!("此物品不可丢弃，可使用生活技能进行销毁。")
        }
        // GameClient Equip.cpp:295.
        "inventory-full" => crate::tr!("你的物品栏已经满了"),
        // GameClient ItemMenu.cpp:113 / 118, item-menu 销毁.
        "menu-destroy-item-lock" => crate::tr!("装备已经锁定，解锁后才能销毁物品。"),
        "menu-destroy-bound-item" => crate::tr!("物品已经认主，请使用生活技能销毁。"),
        // GameClient Equip.cpp:217 / 700 and 227 / 706.
        "mount-change-while-mounted" => crate::tr!("请下坐骑后再更换坐骑"),
        "formal-wear-requires-stand" => crate::tr!("只有在站立状态下才能穿礼服"),
        // GameClient Equip.cpp:610 (use) / Equip.cpp:238, 715 (equip).
        "expired" => crate::tr!("该物品已经过期无法使用。"),
        "equip-expired" => crate::tr!("该物品已经过期无法装备。"),
        // GameClient Equip.cpp:593-596.
        "item-use-mounted" => crate::tr!("在坐骑上不能使用该物品"),
        // GameClient Equip.cpp:601, PK mode charm use.
        "pk-charm-restriction" => crate::tr!("在PK状态下不能使用该物品"),
        // GameClient Equip.cpp:643.
        "vending" => crate::tr!("摆摊状态不能使用该物品"),
        // GameServer GameMain.cpp:19813.
        "item-use-selection-changed" => crate::tr!("使用的物品数量不正确"),
        // GameServer GameMain.cpp:19801 (also sent as a chat line).
        "punished" => crate::tr!("被流放过程中无法使用此物品"),
        // GameClient Equip.cpp:748 / 753 / 809, pet naming and binding.
        "pet-item-required" => crate::tr!("只有宠物才可以命名。"),
        "bound-pet-required" => crate::tr!("宠物认主之后才可以命名。"),
        // GameServer GameMain.cpp:14125 / 14138, item binding.
        "already-bound" => crate::tr!("该物品已经认主"),
        "binding-token-missing" => crate::tr!("没有『认主符』无法认住绑定"),
        // GameServer GameMain.cpp:11515 / GameClient GameMain.cpp:3138.
        "invalid-lock-password" => crate::tr!("解锁密码有误"),
        "item-already-locked" => crate::tr!("装备已经加锁"),
        // GameClient Combined.cpp:1079 / 1094, NPC repair.
        "item-does-not-need-repair" => crate::tr!("您的物品无需修理"),
        "item-not-locked" => crate::tr!("装备没有加锁"),
        "carried-pet-required" => crate::tr!("请先携带宠物"),
        "invalid-pet-name" => crate::tr!("输入文字不合法"),
        "bag-item-required" => crate::tr!("请选择物品栏中的物品"),
        "sex-requirement" => crate::tr!("性别不符合要求，无法使用此物品"),
        "profession-requirement" => crate::tr!("职业不符合要求，无法使用此物品"),
        "level-requirement" => crate::tr!("等级不足，无法使用此物品"),
        "strength-requirement" => crate::tr!("力量不足，无法装备"),
        "celerity-requirement" => crate::tr!("敏捷不足，无法装备"),
        "body-requirement" => crate::tr!("体质不足，无法装备"),
        "soul-requirement" => crate::tr!("精神不足，无法装备"),
        "broken" => crate::tr!("装备已经损坏，无法装备"),
        "dead-pet" => crate::tr!("宠物已经死亡，无法装备"),
        "item-not-equipment" => crate::tr!("此物品不是装备"),
        "wrong-equipment-slot" | "invalid-equipment-slot" => crate::tr!("装备位置不正确"),
        "equipment-must-be-single" => crate::tr!("一次只能装备一件物品"),
        "quick-equipment-swap-forbidden" => crate::tr!("快捷栏中的物品不能直接装备"),
        "craft-equipment-swap-forbidden" => crate::tr!("生活技能或交易栏中的物品不能直接装备"),
        "equipment-operation-required" => crate::tr!("请使用装备操作"),
        "trade-operation-required" => crate::tr!("请使用交易操作"),
        "cursor-slot-operation-required" => crate::tr!("请先放下手中的物品"),
        "quick-items-only" => crate::tr!("快捷栏只能放入可使用的物品"),
        "item-not-batchable" => crate::tr!("这个物品不能批量使用，请一个一个使用"),
        "item-cooldown" => crate::tr!("该物品需要一定时间间隔才能再次使用"),
        "death-immunity-already-active" => crate::tr!("免死丹效果仍在生效中，生效期间不可重复服用"),
        "item-not-usable" | "item-not-client-usable" => crate::tr!("此物品不能使用"),
        "item-requires-equip-action" => crate::tr!("此物品需要装备后使用"),
        "item-use-container-forbidden" => crate::tr!("此处的物品不能使用"),
        "item-use-pending" | "item-use-preparing" => crate::tr!("正在使用物品，请稍候"),
        "item-use-requires-stand" => crate::tr!("只有在站立状态才能使用该物品"),
        "item-script-rejected" | "item-script-missing-path" => crate::tr!("此物品暂时无法使用"),
        "item-script-retained" => crate::tr!("物品没有被消耗"),
        "script-running" => crate::tr!("正在执行其他操作，请稍候"),
        "not-splittable" => crate::tr!("此物品不能拆分"),
        "stale-discard" => crate::tr!("物品已变化，请重新确认"),
        "whole-stack-required" => crate::tr!("请选择整组物品"),
        "same-slot" => crate::tr!("目标位置与原位置相同"),
        "destination-occupied" => crate::tr!("目标位置已有物品"),
        "empty-source-slot" | "empty-item-slot" => crate::tr!("该位置没有物品"),
        "invalid-source-slot" | "invalid-destination-slot" => crate::tr!("物品位置无效"),
        "invalid-container" | "invalid-item-service-container" => crate::tr!("物品栏无效"),
        "invalid-inventory-geometry" => crate::tr!("物品栏数据异常"),
        "invalid-source-item" | "unknown-source-item" | "invalid-item-class" => crate::tr!("物品数据无效"),
        "source-item-date-overflow" => crate::tr!("物品期限数据异常"),
        "invalid-item-command" | "invalid-item-service" => crate::tr!("无效的物品操作"),
        "no-batch-space" => crate::tr!("空间不足，请腾出空格或减少选择"),
        "stale-selection" => crate::tr!("所选物品已变化，请重新选择"),
        "invalid-store-batch" => crate::tr!("所选物品无法批量存取，请检查后重选"),
        "feud-locked-no-repair" => crate::tr!("仇杀锁定期间无法修理装备"),
        _ => return None,
    })
}
