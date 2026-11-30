//! Life-skill crafting and NPC item service reasons (server crafting.rs and
//! the session CraftCommand handler), including completion codes.

pub(super) fn lookup(reason: &str) -> Option<&'static str> {
    Some(match reason {
        // GameServer GameMain.cpp crafting (14692-15549).
        "craft-container-full" => crate::tr!("生活技能物品栏已满"),
        // GameClient Combined.cpp:580.
        "artifact-material" => crate::tr!("神器材料无法用来制造"),
        "missing-materials" => crate::tr!("材料数量不足"),
        // GameClient Combined.cpp:659 / 664 / 669 / 677 (分解).
        "equipment-only" => crate::tr!("只有装备才能分解"),
        "decompose-player-level-too-low" => crate::tr!("主角等级太低无法分解"),
        "dated-equipment" => crate::tr!("藏真阁装备不能被分解"),
        "artifact-equipment" => crate::tr!("神器装备不能被分解"),
        "source-decomposition-rule-missing"
        | "source-decomposition-rule-unavailable"
        | "no-output-roll" => crate::tr!("这件装备不能分解"),
        "epuration-failed" => crate::tr!("精炼失败"),
        "refine-failed" => crate::tr!("无法炼化"),
        "pet-level-too-low" => crate::tr!("宠物等级不够，无法升华"),
        "insufficient-numen" => crate::tr!("元神不足，无法炼化"),
        // GameServer GameMain.cpp:15443 / 15538 / 15544.
        "refine-insufficient-gold" => crate::tr!("金钱不足，无法炼化"),
        "sublime-insufficient-gold" => crate::tr!("金钱不足，无法升华"),
        "sublime-insufficient-numen" => crate::tr!("元神不足，无法升华"),
        // GameClient Combined.cpp:899 / 1044 / 1056 / 1064 (pre-checks).
        "bind-life-too-low" => crate::tr!("生命太少不能滴血认主"),
        "no-pet-to-revive" => crate::tr!("请放入要复活的宠物"),
        "tame-dead-pet" => crate::tr!("宠物死亡无法驯化"),
        "no-pet-to-tame" => crate::tr!("没有需要驯化的宠物"),
        // GameClient Combined.cpp:309-314 (CombItem).
        "item-lock-life-skill" => crate::tr!("物品已经加锁，无法使用生活技能。"),
        "made-equipment" | "made-consumable" => crate::tr!("合成成功"),
        // GameServer GameMain.cpp:14157 / 13220 / 20661.
        "cash-shop-item-not-expired" => crate::tr!("藏珍阁物品未过期无法销毁"),
        "pet-revive-complete" => crate::tr!("宠物已经复活"),
        "enhancement-failed" => crate::tr!("对不起，强化失败！"),
        // GameClient Combined.cpp checks (552-1269).
        "life-skill-not-learned" => crate::tr!("你还没有学这项生活技能"),
        "unidentified-material" => crate::tr!("不能使用未鉴定的材料"),
        "item-cannot-be-epurated" | "source-epuration-cost-missing" => crate::tr!("此物品无法被精炼"),
        "maximum-quality" => crate::tr!("您的材料无需精炼"),
        "material-quantity-too-low" => crate::tr!("精炼物品数量不足"),
        "equipment-required" => crate::tr!("请放入装备"),
        "equipment-has-no-gem-slots" => crate::tr!("装备无法镶嵌宝石"),
        "unidentified-equipment" => crate::tr!("未鉴定的物品无法镶嵌宝石"),
        "ordinary-equipment" => crate::tr!("凡器无法镶嵌宝石"),
        "gem-slots-full" => crate::tr!("能镶嵌的宝石数量已满"),
        "attribute-already-present" => crate::tr!("您的装备已有此属性"),
        "unidentified-gem" => crate::tr!("不能使用未鉴定的宝石"),
        "gem-quality-mismatch" => crate::tr!("宝石的品与装备的品不同"),
        "gem-class-mismatch" => crate::tr!("宝石的类与装备的类不同"),
        "insufficient-gem-slots" => crate::tr!("装备剩余可镶嵌位不足"),
        // GameServer GameMain.cpp:15398-15458 (CombRefine) and
        // 15497-15549 (CombSublime); the level texts are in numeric.rs.
        "refine-unidentified-item" => crate::tr!("未鉴定的物品无法炼化"),
        "sublime-unidentified-item" => crate::tr!("未鉴定的物品无法升华"),
        "refine-maximum-quality" => crate::tr!("您的物品无需炼化"),
        "sublime-maximum-quality" => crate::tr!("您的物品无需升华"),
        "refine-single-item-required" => crate::tr!("一次只能炼华一个物品"),
        "sublime-single-item-required" => crate::tr!("一次只能升华一个物品"),
        "item-cannot-be-refined" => crate::tr!("没有可炼化的物品"),
        "pet-required" => crate::tr!("没有可升华的物品"),
        "source-refinement-cost-missing" => crate::tr!("无法炼化"),
        "sublime-failed" | "source-sublimation-cost-missing" => crate::tr!("无法升华"),
        // GameClient Combined.cpp:557 / 618 / 742 / 796.
        "make-skill-level-too-low" => crate::tr!("您的等级不够，无法制造这件装备"),
        "medicine-skill-level-too-low" => crate::tr!("您的等级不够，无法炼制这种丹药"),
        "epurate-unidentified-item" => crate::tr!("未鉴定的物品不能被精炼"),
        "enchase-player-level-too-low" => crate::tr!("您的等级不够，无法做这类镶嵌"),
        "life-skill-level-too-low" => crate::tr!("生活技能等级不足，无法采集此目标"),
        "player-level-too-low" => crate::tr!("人物等级不足"),
        "unidentified-item" => crate::tr!("未鉴定的物品无法进行此操作"),
        "maximum-class-quality" => crate::tr!("物品品质已经达到上限"),
        "single-item-required" => crate::tr!("一次只能放入一个物品"),
        "missing-gem" => crate::tr!("请放入宝石"),
        "unknown-enchantment" | "source-enchantment-unavailable" => crate::tr!("无法进行这类镶嵌"),
        "enchase-failed" => crate::tr!("镶嵌失败"),
        "empty-craft-container" => crate::tr!("请放入物品"),
        "unknown-recipe" | "source-recipe-unavailable" => crate::tr!("没有这种配方"),
        "invalid-output-item" => crate::tr!("合成结果无效"),
        "invalid-craft-operation" | "invalid-craft-quantity" => crate::tr!("无效的生活技能操作"),
        "craft-recipe-name-too-long" => crate::tr!("配方名称太长"),
        "craft-busy" | "craft-pending" => crate::tr!("正在使用生活技能，请稍候"),
        "decomposed" => crate::tr!("分解成功"),
        "epurated" => crate::tr!("精炼成功"),
        "enchased" => crate::tr!("镶嵌成功"),
        "refined" => crate::tr!("炼化成功"),
        "sublimed" => crate::tr!("升华成功"),
        "pet-tame-complete" => crate::tr!("宠物驯化成功"),
        "repair-complete" => crate::tr!("修理完成"),
        "identify-complete" => crate::tr!("鉴定完成"),
        // CombDestroy: `SendSpcCommand("合成成功", "销毁成功")` (GameMain.cpp:15723).
        "destroyed" => crate::tr!("销毁成功"),
        "no-item" => crate::tr!("没有物品"),
        _ => return None,
    })
}
