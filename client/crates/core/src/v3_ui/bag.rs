//! Bag category classification and sorting helpers for the unified 1,000-slot bag.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum V3ItemCategory {
    All,
    Equipment,
    Materials,
    Potions,
    GemsTalismans,
    ScrollsTokens,
    PetsMounts,
    QuestItems,
    /// Uncategorized misc items. Shown under `全部`, never labeled 「外观」.
    Misc,
}

impl V3ItemCategory {
    pub const ALL_TABS: [Self; 8] = [
        Self::All,
        Self::Equipment,
        Self::Materials,
        Self::Potions,
        Self::GemsTalismans,
        Self::ScrollsTokens,
        Self::PetsMounts,
        Self::QuestItems,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => crate::tr!("全部"),
            Self::Equipment => crate::tr!("装备"),
            Self::Materials => crate::tr!("材料"),
            Self::Potions => crate::tr!("丹药"),
            Self::GemsTalismans => crate::tr!("宝石"),
            Self::ScrollsTokens => crate::tr!("卷轴"),
            Self::PetsMounts => crate::tr!("宠骑"),
            Self::QuestItems => crate::tr!("任务"),
            Self::Misc => crate::tr!("杂物"),
        }
    }

    pub fn short_label(self) -> &'static str {
        self.label()
    }
}

/// Authoritative client-side classifier matching the server across typed
/// `ItemKind` and item-name heuristics so unified bag filters classify
/// equipment, materials, potions, gems, scrolls, pets/mounts, and quest items accurately.
pub fn classify_bag_item(name: &str, kind: crate::ItemKind) -> V3ItemCategory {
    use crate::ItemKind;
    match kind {
        ItemKind::Weapon
        | ItemKind::Hat
        | ItemKind::Adorn
        | ItemKind::Cloth
        | ItemKind::Wrist
        | ItemKind::Shoes
        | ItemKind::Ring => return V3ItemCategory::Equipment,
        ItemKind::Pet | ItemKind::Mount => return V3ItemCategory::PetsMounts,
        ItemKind::Task => return V3ItemCategory::QuestItems,
        ItemKind::Gem | ItemKind::Charm => return V3ItemCategory::GemsTalismans,
        ItemKind::Food | ItemKind::PetFood => return V3ItemCategory::Potions,
        ItemKind::Material => return V3ItemCategory::Materials,
        _ => {}
    }
    let has = |needle: &str| name.contains(needle);
    if has("卷轴") || has("令牌") || has("天兽令") {
        return V3ItemCategory::ScrollsTokens;
    }
    if has("宝石")
        || has("碎片")
        || has("符")
        || has("灵羽")
        || has("强化保护")
        || has("灵泉露")
        || has("兽魂石")
    {
        return V3ItemCategory::GemsTalismans;
    }
    if has("仙子")
        || has("灵兽")
        || has("神兽")
        || has("雪刃虎")
        || has("金猪")
        || has("齐天大圣")
        || has("高乐")
        || has("玉莲")
        || has("玄凰")
        || has("天灵焰")
        || has("云晶雀")
        || has("化神剑")
        || has("烟波浩淼")
        || name == "乌龟"
    {
        return V3ItemCategory::PetsMounts;
    }
    if has("丹") || has("雪莲") || has("宠粮") || has("药") || has("露") {
        return V3ItemCategory::Potions;
    }
    if has("矿")
        || has("灵石")
        || has("草")
        || has("木")
        || has("妖骨")
        || has("兽皮")
        || has("甲片")
        || has("精华")
        || has("丝")
        || has("骨")
        || has("皮")
        || has("胆")
        || has("羽")
    {
        return V3ItemCategory::Materials;
    }
    if has("任务") || has("书信") || has("订单") || has("手帕") || has("树苗") {
        return V3ItemCategory::QuestItems;
    }
    V3ItemCategory::Misc
}

/// The order of the categories in the bag.
pub fn category_sort_rank(cat: V3ItemCategory) -> u8 {
    match cat {
        V3ItemCategory::Equipment => 0,
        V3ItemCategory::ScrollsTokens => 1,
        V3ItemCategory::Potions => 2,
        V3ItemCategory::GemsTalismans => 3,
        V3ItemCategory::Materials => 4,
        V3ItemCategory::PetsMounts => 5,
        V3ItemCategory::QuestItems => 6,
        V3ItemCategory::Misc => 7,
        V3ItemCategory::All => 8,
    }
}

/// Order of source `ItemSlot::kind` (`0..=6`) matching the filter window:
/// 武器 → 头盔 → 项链 → 衣服 → 护腕 → 戒指 → 靴子.
pub fn equip_slot_order(item_kind: u8) -> u8 {
    let bit = super::canonical_equip_slot_kind_bit(i64::from(item_kind));
    if bit == 0 {
        7
    } else {
        bit.trailing_zeros() as u8
    }
}

/// Better materials first.
pub fn material_tier_rank(name: &str) -> u8 {
    if name.contains("灵砂") {
        6
    } else if name.contains("五级") || name.contains("补天") {
        5
    } else if name.contains("四级") || name.contains("仙玉") {
        4
    } else if name.contains("三级") || name.contains("钨金") {
        3
    } else if name.contains("二级") || name.contains("玄铁") {
        2
    } else if name.contains("一级") || name.contains("粗石") {
        1
    } else {
        0
    }
}
