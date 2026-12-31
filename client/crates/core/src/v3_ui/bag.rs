//! What the bag shows: categories, equipment and stacks.

use crate::i18n::name_matches;

// ---------------------------------------------------------------------------
// 1. Infinite Dual-Region Bag UI State & Projection
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum V3BagTab {
    Equipment,
    Items,
}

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
    /// Uncategorized misc items (wire code 5). Shown under `全部`, never labeled 「外观」.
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

/// Authoritative client-side classifier matching the server's `v3::bag::categorize_item`
/// across typed `ItemKind` and item-name heuristics so unified bag filters classify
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiAffixLine {
    pub id: String,
    pub label: String,
    pub value: i32,
    pub unit: String,
    pub is_gold: bool,
}

impl UiAffixLine {
    /// `攻击吸血 +6%`. The server's label has the number in it already.
    pub fn text(&self) -> String {
        if self.label.contains(['+', '-']) || self.value == 0 {
            self.label.clone()
        } else {
            format!("{} +{}{}", self.label, self.value, self.unit)
        }
    }

    /// The line an ordinary item shows for it (`V3Affix::line` of the server).
    pub fn innate_line(&self) -> String {
        let [gold, plain] = crate::i18n::INNATE_LEADS;
        format!("{}{}", if self.is_gold { gold } else { plain }, self.text())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UiEquipEntry {
    pub item_uid: u64,
    pub name: String,
    pub slot_kind: u8,
    /// 0=凡, 1=法, 2=宝, 3=仙, 4=神
    pub tier: u8,
    pub level: u16,
    pub enhance_stars: u8,
    pub affixes: Vec<UiAffixLine>,
    pub enchant_label: Option<String>,
    pub enchant_remaining_secs: u64,
}

impl UiEquipEntry {
    pub fn gold_count(&self) -> usize {
        self.affixes.iter().filter(|a| a.is_gold).count()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiStackEntry {
    pub item_uid: u64,
    pub name: String,
    pub category: V3ItemCategory,
    pub quantity: u64,
    pub mount_affixes: Vec<UiAffixLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiEquipFilterState {
    pub auto_recycle_enabled: bool,
    pub min_tier: u8,
    pub min_affixes: usize,
    pub min_gold_affixes: usize,
    pub required_affix_id: Option<String>,
    pub only_enchanted: bool,
    pub keyword: String,
}

impl Default for UiEquipFilterState {
    fn default() -> Self {
        Self {
            auto_recycle_enabled: false,
            min_tier: 0,
            min_affixes: 0,
            min_gold_affixes: 0,
            required_affix_id: None,
            only_enchanted: false,
            keyword: String::new(),
        }
    }
}

/// Filter equipment rows in the infinite Equipment Bag UI.
pub fn filter_equip_entries<'a>(
    entries: &'a [UiEquipEntry],
    f: &UiEquipFilterState,
) -> Vec<&'a UiEquipEntry> {
    let typed = f.keyword.to_lowercase();
    entries
        .iter()
        .filter(|e| {
            if e.tier < f.min_tier {
                return false;
            }
            if e.affixes.len() < f.min_affixes {
                return false;
            }
            if e.gold_count() < f.min_gold_affixes {
                return false;
            }
            if let Some(ref req) = f.required_affix_id {
                if !e.affixes.iter().any(|a| &a.id == req) {
                    return false;
                }
            }
            if f.only_enchanted && e.enchant_remaining_secs == 0 {
                return false;
            }
            if !typed.is_empty()
                && !name_matches(&e.name, &typed)
                && !e.affixes.iter().any(|a| name_matches(&a.label, &typed))
            {
                return false;
            }
            true
        })
        .collect()
}

/// Filter categorized stack items in the infinite Item Bag UI.
pub fn filter_stack_entries<'a>(
    entries: &'a [UiStackEntry],
    category: V3ItemCategory,
    keyword: &str,
) -> Vec<&'a UiStackEntry> {
    let typed = keyword.to_lowercase();
    entries
        .iter()
        .filter(|i| {
            if category != V3ItemCategory::All && i.category != category {
                return false;
            }
            if !typed.is_empty() && !name_matches(&i.name, &typed) {
                return false;
            }
            true
        })
        .collect()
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

pub fn equip_slot_order(slot_kind: u8) -> u8 {
    // The order of the filter window: 武器 → 头盔 → 项链 → 衣服 → 护腕 → 戒指 → 靴子
    super::canonical_equip_slot_bit(slot_kind).trailing_zeros() as u8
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

/// The bag never shows this one; the reward pages give it out.
const STARTER_PACK: &str = "新手大礼包";

/// The equipment of 3.0 as the bag lists it: best tier, then place, golden
/// affixes and stars. `typed` is in lower case.
pub fn ordered_equips<'a>(
    equips: &'a [UiEquipEntry],
    category: V3ItemCategory,
    typed: &str,
) -> Vec<&'a UiEquipEntry> {
    if !matches!(category, V3ItemCategory::All | V3ItemCategory::Equipment) {
        return Vec::new();
    }
    let mut list: Vec<_> = equips
        .iter()
        .filter(|e| {
            typed.is_empty()
                || name_matches(&e.name, typed)
                || e.affixes.iter().any(|a| name_matches(&a.label, typed))
        })
        .collect();
    list.sort_by(|a, b| {
        b.tier
            .cmp(&a.tier)
            .then_with(|| equip_slot_order(a.slot_kind).cmp(&equip_slot_order(b.slot_kind)))
            .then_with(|| b.gold_count().cmp(&a.gold_count()))
            .then_with(|| b.enhance_stars.cmp(&a.enhance_stars))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.item_uid.cmp(&b.item_uid))
    });
    list
}

/// The stacks of 3.0 as the bag lists them.
pub fn ordered_stacks<'a>(
    stacks: &'a [UiStackEntry],
    category: V3ItemCategory,
    typed: &str,
) -> Vec<&'a UiStackEntry> {
    let mut list = filter_stack_entries(stacks, category, typed);
    list.retain(|stack| stack.name != STARTER_PACK);
    list.sort_by(|a, b| {
        category_sort_rank(a.category)
            .cmp(&category_sort_rank(b.category))
            .then_with(|| material_tier_rank(&b.name).cmp(&material_tier_rank(&a.name)))
            .then_with(|| b.quantity.cmp(&a.quantity))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.item_uid.cmp(&b.item_uid))
    });
    list
}
