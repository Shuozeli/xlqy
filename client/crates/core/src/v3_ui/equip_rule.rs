//! The keep-or-recycle rule for dropped equipment.

use super::*;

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

/// The bit of a 3.0 place in `slot_mask`. The places are 0 武器, 1 头盔,
/// 2 衣服, 3 项链, 4 护腕, 5 靴子, 6 戒指; the bits are in the order of
/// [`canonical_slot_labels`].
pub fn canonical_equip_slot_bit(slot_kind: u8) -> u16 {
    1 << match slot_kind {
        1 => 1,
        2 => 3,
        3 => 2,
        4 => 4,
        5 => 6,
        6 => 5,
        _ => 0,
    }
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

/// Pure client-side mirror of server `should_keep_equipment` for live bag preview.
pub fn should_keep_ui_equip(item: &UiEquipEntry, rule: &UiEquipFilterRule) -> bool {
    if rule.protect_enchanted && (item.enchant_label.is_some() || item.enchant_remaining_secs > 0) {
        return true;
    }
    if rule.protect_enhanced && item.enhance_stars > 0 {
        return true;
    }
    if rule.slot_mask != 0 {
        let bit = canonical_equip_slot_bit(item.slot_kind);
        if (rule.slot_mask & bit) == 0 {
            return false;
        }
    }
    if rule.min_level > 0 && item.level < rule.min_level {
        return false;
    }

    let effective_tiers = rule.effective_tier_mask();
    let tier_bit = 1u8 << item.tier.min(4);
    let tier_enabled = effective_tiers != 0;
    let tier_ok = (effective_tiers & tier_bit) != 0;

    let affix_cnt_enabled = rule.min_affixes > 0;
    let affix_cnt_ok = item.affixes.len() >= usize::from(rule.min_affixes);

    let gold_cnt_enabled = rule.min_gold_affixes > 0;
    let gold_cnt_ok = item.gold_count() >= usize::from(rule.min_gold_affixes);

    let wanted_mask = rule.affix_mask;
    let wanted_enabled = wanted_mask != 0;
    let wanted_ok = if !wanted_enabled {
        false
    } else {
        let mut matched = 0u32;
        for a in &item.affixes {
            if rule.affix_require_gold && !a.is_gold {
                continue;
            }
            if let Some(bit) = canonical_affix_bit(&a.id) {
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

/// Returns `(kept_count, recycled_count)` over `equips` for live filter preview.
pub fn preview_filter_counts(equips: &[UiEquipEntry], rule: &UiEquipFilterRule) -> (usize, usize) {
    let kept = equips.iter().filter(|e| should_keep_ui_equip(e, rule)).count();
    (kept, equips.len().saturating_sub(kept))
}
