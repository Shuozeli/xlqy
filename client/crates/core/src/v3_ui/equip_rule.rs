//! The keep-or-recycle rule for equipment in the unified 1,000-slot `world.bag`.

use crate::item_catalogue::definition_by_id;
use crate::world::{ItemDef, ItemInstance};
use crate::ItemKind;

/// Bit 5 marks an explicitly configured `tier_mask` (matching server `v3::equipment`).
pub const TIER_MASK_EXPLICIT: u8 = 1 << 5;

pub const ALL_TIERS_MASK: u8 = 0b0001_1111;

pub const ALL_SLOTS_MASK: u16 = 0b0111_1111;

pub const CANONICAL_AFFIX_IDS: [&str; 8] = [
    "attack_pct",
    "defense_pct",
    "max_hp_pct",
    "hp_regen",
    "lifesteal",
    "crit_rate",
    "wuxing_atk",
    "wuxing_def",
];

pub fn canonical_affix_specs() -> [(&'static str, &'static str); 8] {
    [
        ("attack_pct", crate::tr!("攻击%")),
        ("defense_pct", crate::tr!("防御%")),
        ("max_hp_pct", crate::tr!("气血%")),
        ("hp_regen", crate::tr!("回血")),
        ("lifesteal", crate::tr!("吸血")),
        ("crit_rate", crate::tr!("暴击")),
        ("wuxing_atk", crate::tr!("五行攻")),
        ("wuxing_def", crate::tr!("五行防")),
    ]
}

pub fn canonical_slot_labels() -> [&'static str; 7] {
    [
        crate::tr!("武器"),
        crate::tr!("头盔"),
        crate::tr!("项链"),
        crate::tr!("衣服"),
        crate::tr!("护腕"),
        crate::tr!("戒指"),
        crate::tr!("靴子"),
    ]
}

pub fn canonical_affix_bit(affix_id: &str) -> Option<u32> {
    CANONICAL_AFFIX_IDS
        .iter()
        .position(|id| *id == affix_id)
        .map(|idx| 1u32 << idx)
}

/// Map `ItemKind` to the canonical `EquipFilterRule::slot_mask` bit:
/// `0=武器, 1=头盔, 2=项链, 3=衣服, 4=护腕, 5=戒指, 6=靴子`.
pub fn canonical_item_kind_bit(kind: ItemKind) -> u16 {
    match kind {
        ItemKind::Weapon => 1 << 0,
        ItemKind::Hat => 1 << 1,
        ItemKind::Adorn => 1 << 2,
        ItemKind::Cloth => 1 << 3,
        ItemKind::Wrist => 1 << 4,
        ItemKind::Ring => 1 << 5,
        ItemKind::Shoes => 1 << 6,
        _ => 0,
    }
}

/// Map source `ItemSlot::kind` (`0=头盔, 1=项链, 2=戒指, 3=护腕, 4=衣服, 5=靴子, 6=武器`)
/// to the canonical `EquipFilterRule::slot_mask` bit (matching server `canonical_item_kind_bit`).
pub fn canonical_equip_slot_kind_bit(equip_slot: i64) -> u16 {
    match equip_slot {
        6 => 1 << 0,
        0 => 1 << 1,
        1 => 1 << 2,
        4 => 1 << 3,
        3 => 1 << 4,
        2 => 1 << 5,
        5 => 1 << 6,
        _ => 0,
    }
}

/// Match an innate affix display line (`★ 天生：攻击百分比 +8%` or English) to its canonical bit.
pub fn affix_line_bit(line: &str) -> Option<u32> {
    let keywords: [([&str; 2], u32); 8] = [
        ([crate::tr!("攻击百分比"), "Attack %"], 1 << 0),
        ([crate::tr!("防御百分比"), "Defense %"], 1 << 1),
        ([crate::tr!("气血百分比"), "Max HP %"], 1 << 2),
        ([crate::tr!("每秒回血"), "HP Regen"], 1 << 3),
        ([crate::tr!("攻击吸血"), "Lifesteal"], 1 << 4),
        ([crate::tr!("暴击率"), "Crit Rate"], 1 << 5),
        ([crate::tr!("五行攻击"), "Five-Element Atk"], 1 << 6),
        ([crate::tr!("五行防御"), "Five-Element Def"], 1 << 7),
    ];
    keywords
        .iter()
        .find(|(keys, _)| keys.iter().any(|k| line.contains(k)))
        .map(|(_, bit)| *bit)
}

/// Composable multi-dimensional equipment filter rule mirroring server `EquipFilterRule` 1:1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiEquipFilterRule {
    pub auto_recycle: bool,
    /// `0` = Any (OR), `1` = All (AND)
    pub match_mode: u8,
    /// Explicit 5-bit tier mask (bits 0..4 = 凡/法/宝/仙/神) OR'd with `TIER_MASK_EXPLICIT`.
    pub tier_mask: u8,
    /// Slot bitmask (bits 0..6: 武器/头盔/项链/衣服/护腕/戒指/靴子). `0` = all slots.
    pub slot_mask: u16,
    pub min_level: u16,
    pub min_affixes: u8,
    pub min_gold_affixes: u8,
    pub affix_mask: u32,
    pub affix_match_all: bool,
    pub affix_require_gold: bool,
    pub protect_enchanted: bool,
    pub protect_enhanced: bool,
}

impl Default for UiEquipFilterRule {
    fn default() -> Self {
        Self::preset_keep_immortal_plus()
    }
}

impl UiEquipFilterRule {
    pub fn tier_mask_from_min(min_tier: u8) -> u8 {
        let mut mask = 0u8;
        for t in (min_tier.min(4))..5 {
            mask |= 1u8 << t;
        }
        TIER_MASK_EXPLICIT | mask
    }

    pub fn effective_tier_mask(&self) -> u8 {
        if (self.tier_mask & TIER_MASK_EXPLICIT) != 0 {
            self.tier_mask & ALL_TIERS_MASK
        } else if self.tier_mask != 0 {
            self.tier_mask & ALL_TIERS_MASK
        } else {
            0b0001_1000 // Immortal + Divine fallback
        }
    }

    pub fn lowest_checked_tier(&self) -> u8 {
        let m = self.effective_tier_mask();
        for t in 0u8..5 {
            if (m & (1u8 << t)) != 0 {
                return t;
            }
        }
        4
    }

    pub fn has_tier(&self, tier: u8) -> bool {
        self.effective_tier_mask() & (1 << tier) != 0
    }

    pub fn toggle_tier(&mut self, tier: u8) {
        self.tier_mask = TIER_MASK_EXPLICIT | (self.effective_tier_mask() ^ (1 << tier));
    }

    pub fn has_all_slots(&self) -> bool {
        self.slot_mask == 0 || self.slot_mask & ALL_SLOTS_MASK == ALL_SLOTS_MASK
    }

    pub fn has_slot(&self, slot: u8) -> bool {
        self.has_all_slots() || self.slot_mask & (1 << slot) != 0
    }

    /// With all places chosen a tap chooses that one alone.
    pub fn toggle_slot(&mut self, slot: u8) {
        self.slot_mask ^= 1 << slot;
        if self.has_all_slots() {
            self.slot_mask = 0;
        }
    }

    /// Preset: 全收 (keep all 5 tiers, auto-recycle off).
    pub fn preset_keep_all() -> Self {
        Self {
            auto_recycle: false,
            match_mode: 0,
            tier_mask: TIER_MASK_EXPLICIT | ALL_TIERS_MASK,
            slot_mask: 0,
            min_level: 0,
            min_affixes: 0,
            min_gold_affixes: 0,
            affix_mask: 0,
            affix_match_all: false,
            affix_require_gold: false,
            protect_enchanted: true,
            protect_enhanced: true,
        }
    }

    /// Preset: 留极品词条 (keep 仙/神 OR >=1 gold affix OR >=3 affixes).
    pub fn preset_keep_gold_affix() -> Self {
        Self {
            auto_recycle: true,
            match_mode: 0,
            tier_mask: TIER_MASK_EXPLICIT | 0b0001_1000,
            slot_mask: 0,
            min_level: 0,
            min_affixes: 3,
            min_gold_affixes: 1,
            affix_mask: 0,
            affix_match_all: false,
            affix_require_gold: false,
            protect_enchanted: true,
            protect_enhanced: true,
        }
    }

    /// Preset: 留仙神 (keep 仙/神 OR >=1 gold affix), the server's default.
    pub fn preset_keep_immortal_plus() -> Self {
        Self {
            auto_recycle: true,
            match_mode: 0,
            tier_mask: TIER_MASK_EXPLICIT | 0b0001_1000,
            slot_mask: 0,
            min_level: 0,
            min_affixes: 0,
            min_gold_affixes: 1,
            affix_mask: 0,
            affix_match_all: false,
            affix_require_gold: false,
            protect_enchanted: true,
            protect_enhanced: true,
        }
    }

    /// Preset: 只留神器 (AND mode, Divine tier only, keeps enchanted/enhanced).
    pub fn preset_divine_only() -> Self {
        Self {
            auto_recycle: true,
            match_mode: 1,
            tier_mask: TIER_MASK_EXPLICIT | (1 << 4),
            slot_mask: 0,
            min_level: 0,
            min_affixes: 0,
            min_gold_affixes: 0,
            affix_mask: 0,
            affix_match_all: false,
            affix_require_gold: false,
            protect_enchanted: true,
            protect_enhanced: true,
        }
    }
}

/// Canonical slot bit for a bag item (0 for non-gear / pets / mounts).
fn bag_item_slot_bit(item: &ItemInstance, defs: &[ItemDef]) -> u16 {
    if let Some(def) = definition_by_id(defs, &item.definition_id) {
        let bit = canonical_item_kind_bit(def.kind);
        if bit != 0 {
            return bit;
        }
        if def.kind != ItemKind::Unknown {
            return 0;
        }
    }
    if item.equippable {
        canonical_equip_slot_kind_bit(item.equip_slot)
    } else {
        0
    }
}

/// Whether `item` is one of the 7 equipment pieces evaluated by `UiEquipFilterRule`.
pub fn is_bag_filter_equipment(item: &ItemInstance, defs: &[ItemDef]) -> bool {
    bag_item_slot_bit(item, defs) != 0
}

/// Pure client-side mirror of server `should_keep_bag_slot` for live `world.bag` preview.
pub fn should_keep_bag_item(
    item: &ItemInstance,
    defs: &[ItemDef],
    rule: &UiEquipFilterRule,
) -> bool {
    let slot_bit = bag_item_slot_bit(item, defs);
    if slot_bit == 0 {
        return true;
    }
    if item.bound || !item.inlay_stacks.is_empty() || !item.refine_lines.is_empty() {
        return true;
    }
    if rule.protect_enchanted
        && (!item.v3_enchant_label.is_empty() || item.v3_enchant_remaining_secs > 0)
    {
        return true;
    }
    if rule.protect_enhanced && item.enchant > 0 {
        return true;
    }
    if rule.slot_mask != 0 && (rule.slot_mask & slot_bit) == 0 {
        return false;
    }
    let level = definition_by_id(defs, &item.definition_id)
        .map_or(0, |d| d.req.level.clamp(0, i64::from(u16::MAX)) as u16);
    if rule.min_level > 0 && level < rule.min_level {
        return false;
    }

    let effective_tiers = rule.effective_tier_mask();
    let tier_bit = 1u8 << (item.item_class.clamp(0, 4) as u8);
    let tier_enabled = effective_tiers != 0;
    let tier_ok = (effective_tiers & tier_bit) != 0;

    let affix_cnt = item.v3_innate_affixes.len();
    let gold_cnt = item
        .v3_innate_affixes
        .iter()
        .filter(|l| l.starts_with('★'))
        .count();

    let affix_cnt_enabled = rule.min_affixes > 0;
    let affix_cnt_ok = affix_cnt >= usize::from(rule.min_affixes);

    let gold_cnt_enabled = rule.min_gold_affixes > 0;
    let gold_cnt_ok = gold_cnt >= usize::from(rule.min_gold_affixes);

    let wanted_mask = rule.affix_mask;
    let wanted_enabled = wanted_mask != 0;
    let wanted_ok = if !wanted_enabled {
        false
    } else {
        let mut matched = 0u32;
        for line in &item.v3_innate_affixes {
            if rule.affix_require_gold && !line.starts_with('★') {
                continue;
            }
            if let Some(bit) = affix_line_bit(line) {
                if (wanted_mask & bit) != 0 {
                    matched |= bit;
                }
            }
        }
        if rule.affix_match_all {
            (matched & wanted_mask) == wanted_mask
        } else {
            matched != 0
        }
    };

    if rule.match_mode == 1 {
        if tier_enabled && !tier_ok {
            return false;
        }
        if affix_cnt_enabled && !affix_cnt_ok {
            return false;
        }
        if gold_cnt_enabled && !gold_cnt_ok {
            return false;
        }
        if wanted_enabled && !wanted_ok {
            return false;
        }
        true
    } else {
        (tier_enabled && tier_ok)
            || (affix_cnt_enabled && affix_cnt_ok)
            || (gold_cnt_enabled && gold_cnt_ok)
            || (wanted_enabled && wanted_ok)
    }
}

/// Returns `(kept_count, recycled_count)` over equipment in `world.bag` for live filter preview.
pub fn preview_bag_filter_counts(
    bag: &[ItemInstance],
    defs: &[ItemDef],
    rule: &UiEquipFilterRule,
) -> (usize, usize) {
    let mut kept = 0usize;
    let mut recycled = 0usize;
    for item in bag {
        if !is_bag_filter_equipment(item, defs) {
            continue;
        }
        if should_keep_bag_item(item, defs, rule) {
            kept += 1;
        } else {
            recycled += 1;
        }
    }
    (kept, recycled)
}

#[cfg(test)]
#[path = "equip_rule_tests.rs"]
mod tests;
