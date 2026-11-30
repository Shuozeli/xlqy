//! Reasons with an original-game equivalent must use the source text exactly.

use crate::action_feedback::rejection_message;

fn assert_wording(cases: &[(&str, &str)]) {
    for (reason, expected) in cases {
        // Act
        let text = rejection_message(reason);
        // Assert
        assert_eq!(&text, expected, "{reason:?}");
    }
}

#[test]
fn skill_cast_reasons_use_blade2_use_skill_messages() {
    // Arrange (blade2 KmSpc.cpp:211-327)
    let cases = [
        ("cooldown", "重复使用该技能需要一定时间间隔"),
        ("transformed", "该状态不能使用技能"),
        ("teleport-out-of-range", "距离过远，无法瞬移"),
        ("cast-item-missing", "物品不足，无法使用该技能"),
        ("target-required", "需要施法目标"),
        ("out-of-range", "距离太远"),
        ("Skill has no level", "无法使用没有等级的技能"),
    ];
    // Act / Assert
    assert_wording(&cases);
}

#[test]
fn skill_point_reasons_use_skill_window_wording() {
    // Arrange (GameClient Skill.cpp:425-458, blade2 KmSkill.cpp:1593)
    let cases = [
        ("Need 400 proficiency", "熟练度不足，无法加点"),
        ("Need level 80", "加点需要等级 80"),
        ("Need 5 school points", "加点需要点数 5"),
        ("Need 12 numen", "需要元神 12"),
        ("Need level 5 天默人间", "需要5级天默人间"),
        (
            "Skill not learned",
            "此技能没有学会，战斗技能找职业传功长老学习，生活技能找生活技能指导员学习。",
        ),
        (
            "Level-zero skill cannot enter quick bar",
            "没有等级的技能不能放到这里",
        ),
        (
            "Passive skill cannot enter quick bar",
            "被动技能不能放到这里",
        ),
        (
            "passive-skill-not-castable",
            "被动技能加点后直接起效，不必拿起使用",
        ),
    ];
    // Act / Assert
    assert_wording(&cases);
}

#[test]
fn item_reasons_use_equipment_window_wording() {
    // Arrange (GameClient Equip.cpp, GameServer GameMain.cpp)
    let cases = [
        ("item-lock", "物品装备已经加锁，无法销毁。"),
        ("bound-item", "此物品不可丢弃，可使用生活技能进行销毁。"),
        ("inventory-full", "你的物品栏已经满了"),
        ("expired", "该物品已经过期无法使用。"),
        ("equip-expired", "该物品已经过期无法装备。"),
        ("item-use-mounted", "在坐骑上不能使用该物品"),
        ("vending-mounted", "在坐骑上不能摆摊"),
        ("pk-charm-restriction", "在PK状态下不能使用该物品"),
        ("already-bound", "该物品已经认主"),
        ("binding-token-missing", "没有『认主符』无法认住绑定"),
        ("invalid-lock-password", "解锁密码有误"),
    ];
    // Act / Assert
    assert_wording(&cases);
}

#[test]
fn commerce_reasons_use_shop_stall_and_trade_wording() {
    // Arrange (GameServer GameMain.cpp shop/stall/trade, GameClient SaleItem/Trade.cpp)
    let cases = [
        ("item-not-in-shop", "商店不存在此物品"),
        ("insufficient-gold", "金钱不足"),
        ("too-close-to-npc", "摆摊位置距离NPC太近"),
        ("buyer-level-too-low", "自己不到20级无法摆摊交易"),
        ("seller-not-vending", "对方已经停止摆摊"),
        ("trade-level-too-low", "20级以下不能交易"),
        ("trade-honor-too-high", "你的PK值超过20无法交易"),
        ("trade-player-busy", "对方正在交易中"),
        ("normal-shop-disabled-outside-city", "回城后才能出售！"),
        ("sell-cash-shop-item", "藏珍阁物品不能卖出"),
        ("sell-bound-item", "认主绑定物品不能卖出"),
        ("sale-bound-item", "此物品不可交易"),
        ("vending-insufficient-gold", "您的仙币不足"),
    ];
    // Act / Assert
    assert_wording(&cases);
}

#[test]
fn crafting_and_world_reasons_use_original_wording() {
    // Arrange (GameClient Combined.cpp, GameServer GameMain.cpp)
    let cases = [
        ("craft-container-full", "生活技能物品栏已满"),
        ("missing-materials", "材料数量不足"),
        ("gem-slots-full", "能镶嵌的宝石数量已满"),
        ("life-skill-not-learned", "你还没有学这项生活技能"),
        ("made-equipment", "合成成功"),
        ("nothing-found", "您什么也没有找到"),
        ("appearance-action-mounted", "在坐骑上不能做表情"),
        ("already-running", "仙侣助手已经启动了！"),
        ("player-level-too-low:20", "在这里采集挖矿需要角色达到20级"),
    ];
    // Act / Assert
    assert_wording(&cases);
}

#[test]
fn life_skill_and_refine_reasons_use_the_operation_specific_original_text() {
    // Arrange (GameClient Combined.cpp:557-874, GameServer GameMain.cpp:15398-15549)
    let cases = [
        ("make-skill-level-too-low", "您的等级不够，无法制造这件装备"),
        ("medicine-skill-level-too-low", "您的等级不够，无法炼制这种丹药"),
        ("missing-material:铁矿石", "缺少材料铁矿石或数量不正确"),
        ("missing-item:无瑕升级宝石", "没有无瑕升级宝石或数量不正确"),
        ("artifact-material", "神器材料无法用来制造"),
        ("equipment-only", "只有装备才能分解"),
        ("decompose-player-level-too-low", "主角等级太低无法分解"),
        ("artifact-equipment", "神器装备不能被分解"),
        ("source-decomposition-rule-missing", "这件装备不能分解"),
        ("epurate-unidentified-item", "未鉴定的物品不能被精炼"),
        ("refine-unidentified-item", "未鉴定的物品无法炼化"),
        ("sublime-unidentified-item", "未鉴定的物品无法升华"),
        ("refine-maximum-quality", "您的物品无需炼化"),
        ("sublime-maximum-quality", "您的物品无需升华"),
        ("refine-player-level-too-low:30", "炼化此物品需要角色达到30级"),
        ("sublime-player-level-too-low:45", "升华此物品需要角色达到45级"),
        ("refine-single-item-required", "一次只能炼华一个物品"),
        ("sublime-single-item-required", "一次只能升华一个物品"),
        ("item-cannot-be-refined", "没有可炼化的物品"),
        ("pet-required", "没有可升华的物品"),
        ("sublime-insufficient-numen", "元神不足，无法升华"),
        ("source-refinement-cost-missing", "无法炼化"),
        ("source-sublimation-cost-missing", "无法升华"),
        ("enchase-player-level-too-low", "您的等级不够，无法做这类镶嵌"),
    ];
    // Act / Assert
    assert_wording(&cases);
}
