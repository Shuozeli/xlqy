//! XLQY 3.0 equipment generation, auto-identification, 寻道大千-style drop
//! filtering & one-click recycle, and single-item 24h non-stackable
//! enchantment. A piece keeps the tier it dropped with.

use rand::Rng;
use serde::{Deserialize, Serialize};

use super::config::{AffixDef, DynamicRatesConfig, EquipTier, EquipmentRulesConfig};
use super::dynamic_rates::EffectiveDropMultipliers;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct V3Affix {
    pub id: String,
    pub label: String,
    pub value: i32,
    pub unit: String,
    pub is_gold: bool,
}

impl V3Affix {
    /// The line an item shows for it.
    pub fn line(&self) -> String {
        let prefix = if self.is_gold {
            crate::tr!("★ 天生：")
        } else {
            crate::tr!("• 天生：")
        };
        format!("{prefix}{} +{}{}", self.label, self.value, self.unit)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct V3TempEnchant {
    pub direction_id: String,
    pub label: String,
    pub value: i32,
    pub unit: String,
    pub expires_at_ms: u64,
}

impl V3TempEnchant {
    pub fn is_active(&self, now_ms: u64) -> bool {
        self.expires_at_ms > now_ms
    }

    pub fn remaining_seconds(&self, now_ms: u64) -> u64 {
        self.expires_at_ms.saturating_sub(now_ms) / 1_000
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct V3EquipmentItem {
    pub item_uid: u64,
    pub name: String,
    pub slot_kind: u8,
    pub tier: EquipTier,
    pub level: u16,
    pub enhance_stars: u8,
    pub affixes: Vec<V3Affix>,
    pub temp_enchant: Option<V3TempEnchant>,
}

impl V3EquipmentItem {
    pub fn gold_affix_count(&self) -> usize {
        self.affixes.iter().filter(|a| a.is_gold).count()
    }

    pub fn has_active_enchant(&self, now_ms: u64) -> bool {
        self.temp_enchant
            .as_ref()
            .is_some_and(|e| e.is_active(now_ms))
    }
}

/// Canonical 8-affix bit positions matching `equipment_rules::affix_pool`.
pub const CANONICAL_AFFIX_IDS: [&str; 8] = [
    "attack_pct",  // bit 0: 攻击%
    "defense_pct", // bit 1: 防御%
    "max_hp_pct",  // bit 2: 气血%
    "hp_regen",    // bit 3: 回血
    "lifesteal",   // bit 4: 吸血
    "crit_rate",   // bit 5: 暴击
    "wuxing_atk",  // bit 6: 五行攻
    "wuxing_def",  // bit 7: 五行防
];

/// Bit 5 marks an explicitly configured `tier_mask` (so `tier_mask == TIER_MASK_EXPLICIT`
/// cleanly means "all 5 tiers unchecked" vs legacy `tier_mask == 0` fallback to `always_keep_min_tier`).
pub const TIER_MASK_EXPLICIT: u8 = 1 << 5;
pub const ALL_TIERS_MASK: u8 = 0b0001_1111;
/// 7 equipment slots (bits 0..6: 武器/头盔/项链/衣服/护腕/戒指/靴子).
pub const ALL_SLOTS_MASK: u16 = 0b0111_1111;

pub fn canonical_affix_bit(affix_id: &str) -> Option<u32> {
    CANONICAL_AFFIX_IDS
        .iter()
        .position(|id| *id == affix_id)
        .map(|idx| 1u32 << idx)
}

/// The bit of a 3.0 place in `slot_mask`. The places are 0 武器, 1 头盔,
/// 2 衣服, 3 项链, 4 护腕, 5 靴子, 6 戒指; the bits are in the order of the
/// filter window: 武器/头盔/项链/衣服/护腕/戒指/靴子.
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

/// Translate `ItemSlot::kind` (`0=头盔, 1=项链, 2=戒指, 3=护腕, 4=衣服, 5=靴子, 6=武器`)
/// to `EquipFilterRule::slot_mask` (`bit 0=武器, 1=头盔, 2=项链, 3=衣服, 4=护腕, 5=戒指, 6=靴子`).
pub fn canonical_item_kind_bit(item_kind: u8) -> u16 {
    match item_kind {
        6 => 1 << 0, // 武器
        0 => 1 << 1, // 头盔
        1 => 1 << 2, // 项链
        4 => 1 << 3, // 衣服
        3 => 1 << 4, // 护腕
        2 => 1 << 5, // 戒指
        5 => 1 << 6, // 靴子
        _ => 0,
    }
}

fn default_true() -> bool {
    true
}

/// Composable multi-dimensional equipment filter rule (persisted server-side).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipFilterRule {
    pub auto_recycle_enabled: bool,
    /// `0` = Any (OR: satisfy any enabled criterion), `1` = All (AND: satisfy every enabled criterion).
    #[serde(default)]
    pub match_mode: u8,
    /// Explicit 5-bit tier mask (bits 0..4 = 凡/法/宝/仙/神) OR'd with `TIER_MASK_EXPLICIT` (`0x20`).
    /// When `0` (legacy saved rule), falls back to `tier >= always_keep_min_tier`.
    #[serde(default)]
    pub tier_mask: u8,
    /// Slot bitmask (bits 0..6: 武器/头盔/项链/衣服/护腕/戒指/靴子). `0` = all slots allowed.
    #[serde(default)]
    pub slot_mask: u16,
    /// Minimum equipment level gate (`0` = no level gate).
    #[serde(default)]
    pub min_level: u16,
    /// Keep any item whose total affix count >= `min_affix_count` (`0` = disabled).
    pub min_affix_count: usize,
    /// Keep any item with at least this many gold affixes (`0` = disabled).
    pub min_gold_affixes: usize,
    /// Bitmask of wanted affixes over `CANONICAL_AFFIX_IDS` (bits 0..7).
    #[serde(default)]
    pub affix_mask: u32,
    /// When `true`, item must contain ALL checked affixes in `affix_mask` (default `false` = any one).
    #[serde(default)]
    pub affix_match_all: bool,
    /// When `true`, wanted affixes in `affix_mask` only count if they rolled GOLD.
    #[serde(default)]
    pub affix_require_gold: bool,
    /// Safety lock: always keep equipment with an active temporary enchant.
    #[serde(default = "default_true")]
    pub protect_enchanted: bool,
    /// Safety lock: always keep equipment with `enhance_stars > 0`.
    #[serde(default = "default_true")]
    pub protect_enhanced: bool,
    /// Legacy/string list of wanted affix IDs (merged with `affix_mask`).
    #[serde(default)]
    pub keep_if_any_affix_ids: Vec<String>,
    /// Legacy minimum tier threshold (used when `tier_mask == 0`).
    pub always_keep_min_tier: EquipTier,
}

impl EquipFilterRule {
    pub fn tier_mask_from_min(min_tier: EquipTier) -> u8 {
        let mut mask = 0u8;
        for t in (min_tier.index())..5 {
            mask |= 1u8 << t;
        }
        mask
    }

    pub fn effective_tier_mask(&self) -> u8 {
        if (self.tier_mask & TIER_MASK_EXPLICIT) != 0 {
            self.tier_mask & ALL_TIERS_MASK
        } else if self.tier_mask != 0 {
            self.tier_mask & ALL_TIERS_MASK
        } else {
            Self::tier_mask_from_min(self.always_keep_min_tier)
        }
    }

    pub fn effective_affix_mask(&self) -> u32 {
        let mut m = self.affix_mask;
        for id in &self.keep_if_any_affix_ids {
            if let Some(bit) = canonical_affix_bit(id) {
                m |= bit;
            }
        }
        m
    }
}

impl EquipFilterRule {
    /// The default until 3.0.4: nothing is recycled by itself, and three
    /// lines of any kind keep a piece.
    pub fn default_before_3_0_4() -> Self {
        Self {
            auto_recycle_enabled: false,
            min_affix_count: 3,
            ..Self::default()
        }
    }
}

/// 宝器 and below are recycled as they drop, unless they have a gold line
/// (owner, 2026-12-27). Who wants to keep them changes the rule.
impl Default for EquipFilterRule {
    fn default() -> Self {
        Self {
            auto_recycle_enabled: true,
            match_mode: 0,
            tier_mask: TIER_MASK_EXPLICIT | Self::tier_mask_from_min(EquipTier::Immortal),
            slot_mask: 0,
            min_level: 0,
            min_affix_count: 0,
            min_gold_affixes: 1,
            affix_mask: 0,
            affix_match_all: false,
            affix_require_gold: false,
            protect_enchanted: true,
            protect_enhanced: true,
            keep_if_any_affix_ids: Vec::new(),
            always_keep_min_tier: EquipTier::Immortal,
        }
    }
}

/// Shared composable filter predicate for both `V3EquipmentItem` and `world.bag` `ItemSlot`.
#[allow(clippy::too_many_arguments)]
fn should_keep_fields(
    slot_bit: u16,
    tier: EquipTier,
    level: u16,
    enhance_stars: u8,
    affixes: &[V3Affix],
    has_active_enchant: bool,
    rule: &EquipFilterRule,
) -> bool {
    // 1. Safety protection locks always preserve enchanted / enhanced gear.
    if rule.protect_enchanted && has_active_enchant {
        return true;
    }
    if rule.protect_enhanced && enhance_stars > 0 {
        return true;
    }

    // 2. Hard pre-gates: slot bitmask & minimum level.
    if rule.slot_mask != 0 && (rule.slot_mask & slot_bit) == 0 {
        return false;
    }
    if rule.min_level > 0 && level < rule.min_level {
        return false;
    }

    // 3. Composable criteria: tier mask, min affix count, min gold affixes, wanted affixes.
    let effective_tiers = rule.effective_tier_mask();
    let tier_bit = 1u8 << (tier.index() as u8);
    let tier_enabled = effective_tiers != 0;
    let tier_ok = (effective_tiers & tier_bit) != 0;

    let affix_cnt_enabled = rule.min_affix_count > 0;
    let affix_cnt_ok = affixes.len() >= rule.min_affix_count;

    let gold_cnt = affixes.iter().filter(|a| a.is_gold).count();
    let gold_cnt_enabled = rule.min_gold_affixes > 0;
    let gold_cnt_ok = gold_cnt >= rule.min_gold_affixes;

    let wanted_mask = rule.effective_affix_mask();
    let wanted_enabled = wanted_mask != 0 || !rule.keep_if_any_affix_ids.is_empty();
    let wanted_ok = if !wanted_enabled {
        false
    } else if wanted_mask != 0 {
        let mut matched = 0u32;
        for a in affixes {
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
    } else {
        affixes.iter().any(|a| {
            (!rule.affix_require_gold || a.is_gold)
                && rule.keep_if_any_affix_ids.iter().any(|w| w == &a.id)
        })
    };

    if rule.match_mode == 1 {
        // AND mode: item must satisfy every enabled criterion.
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
        // OR mode: item is kept if it satisfies any enabled criterion.
        (tier_enabled && tier_ok)
            || (affix_cnt_enabled && affix_cnt_ok)
            || (gold_cnt_enabled && gold_cnt_ok)
            || (wanted_enabled && wanted_ok)
    }
}

/// Returns `true` if `item` should be KEPT (not recycled) under `rule`.
pub fn should_keep_equipment(item: &V3EquipmentItem, rule: &EquipFilterRule) -> bool {
    should_keep_fields(
        canonical_equip_slot_bit(item.slot_kind),
        item.tier,
        item.level,
        item.enhance_stars,
        &item.affixes,
        item.temp_enchant.is_some(),
        rule,
    )
}

/// Returns `true` if an `ItemSlot` in `world.bag` should be KEPT (not recycled)
/// under `rule`. Non-equipment, bound, inlaid, or refined gear is always kept.
pub fn should_keep_bag_slot(
    item: &crate::models::ItemSlot,
    level: u16,
    now_ms: u64,
    rule: &EquipFilterRule,
) -> bool {
    if item.kind > 6 || item.bound || !item.inlay_stacks.is_empty() || !item.refine_lines.is_empty()
    {
        return true;
    }
    let has_active_enchant = if now_ms == 0 {
        item.v3_enchant_expires_ms > 0
    } else {
        item.v3_enchant_expires_ms > now_ms
    };
    should_keep_fields(
        canonical_item_kind_bit(item.kind),
        EquipTier::from_item_class(item.item_class.clamp(0, 4) as u8),
        level,
        item.enchant,
        &item.innate_affixes,
        has_active_enchant,
        rule,
    )
}

/// Roll a single monster's equipment drop using config-driven tables and
/// dynamic multipliers. Returns `None` if no equipment dropped.
pub fn roll_equipment_drop<R: Rng + ?Sized>(
    source_key: &str,
    item_uid: u64,
    base_name: &str,
    slot_kind: u8,
    level: u16,
    mult: EffectiveDropMultipliers,
    eq_cfg: &EquipmentRulesConfig,
    rate_cfg: &DynamicRatesConfig,
    rng: &mut R,
) -> Option<V3EquipmentItem> {
    let table = eq_cfg.monster_drop_tables.get(source_key)?;
    let eff_drop = (table.drop_chance * mult.equip_drop_mult).min(rate_cfg.caps.max_equip_drop_rate);
    if rng.gen::<f64>() >= eff_drop {
        return None;
    }
    let tier = pick_weighted_tier(&table.tier_weights, rng)?;
    let affixes = roll_affixes_for_tier(tier, mult.gold_affix_mult, eq_cfg, rate_cfg, rng);
    Some(V3EquipmentItem {
        item_uid,
        name: base_name.to_string(),
        slot_kind,
        tier,
        level,
        enhance_stars: 0,
        affixes,
        temp_enchant: None,
    })
}

fn pick_weighted_tier<R: Rng + ?Sized>(
    weights: &std::collections::HashMap<EquipTier, u32>,
    rng: &mut R,
) -> Option<EquipTier> {
    let ordered = [
        EquipTier::Mortal,
        EquipTier::Spirit,
        EquipTier::Treasure,
        EquipTier::Immortal,
        EquipTier::Divine,
    ];
    let total: u32 = ordered
        .iter()
        .map(|t| weights.get(t).copied().unwrap_or(0))
        .sum();
    if total == 0 {
        return None;
    }
    let mut roll = rng.gen_range(0..total);
    for t in ordered {
        let w = weights.get(&t).copied().unwrap_or(0);
        if roll < w {
            return Some(t);
        }
        roll -= w;
    }
    Some(EquipTier::Mortal)
}

/// Pure-random affix generator from `equipment_rules` in `world_tables.fbs` (no per-map bias).
pub fn roll_affixes_for_tier<R: Rng + ?Sized>(
    tier: EquipTier,
    gold_affix_mult: f64,
    eq_cfg: &EquipmentRulesConfig,
    rate_cfg: &DynamicRatesConfig,
    rng: &mut R,
) -> Vec<V3Affix> {
    let Some(rule) = eq_cfg.tier_affix_rules.get(&tier) else {
        return Vec::new();
    };
    let total_w: u32 = rule.count_weights.iter().map(|c| c[1]).sum();
    let count = if total_w == 0 {
        1
    } else {
        let mut r = rng.gen_range(0..total_w);
        let mut chosen = 1usize;
        for pair in &rule.count_weights {
            if r < pair[1] {
                chosen = pair[0] as usize;
                break;
            }
            r -= pair[1];
        }
        chosen
    };

    let eff_gold = (rule.base_gold_chance * gold_affix_mult).min(rate_cfg.caps.max_gold_affix_rate);
    roll_affixes(
        count,
        rule.guaranteed_gold,
        eff_gold,
        &eq_cfg.affix_pool,
        rng,
    )
}

/// `count` lines from `pool`, each gold with `gold_chance`; with `sure_gold`
/// the first one always is.
pub fn roll_affixes<R: Rng + ?Sized>(
    count: usize,
    sure_gold: bool,
    gold_chance: f64,
    pool: &[AffixDef],
    rng: &mut R,
) -> Vec<V3Affix> {
    if pool.is_empty() {
        return Vec::new();
    }

    let mut out = Vec::with_capacity(count);
    let mut used_idx = Vec::with_capacity(count);
    for i in 0..count {
        // Prefer distinct affix types when pool size allows.
        let mut idx = rng.gen_range(0..pool.len());
        if used_idx.len() < pool.len() {
            while used_idx.contains(&idx) {
                idx = rng.gen_range(0..pool.len());
            }
        }
        used_idx.push(idx);
        let def = &pool[idx];
        let is_gold = (sure_gold && i == 0) || rng.gen::<f64>() < gold_chance;
        let [lo, hi] = if is_gold {
            def.gold_range
        } else {
            def.normal_range
        };
        let value = if hi > lo { rng.gen_range(lo..=hi) } else { lo };
        out.push(V3Affix {
            id: def.id.clone(),
            label: def.label.clone(),
            value,
            unit: def.unit.clone(),
            is_gold,
        });
    }
    out
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecycleSummary {
    pub recycled_count: usize,
    pub money_gained: u64,
    pub numen_gained: u64,
    pub enhance_gem_shards: u32,
}

/// Recycle a batch of equipment tiers into 「钱」 + 元神 + optional shards.
pub fn recycle_tiers_batch<R: Rng + ?Sized>(
    tiers: &[EquipTier],
    eq_cfg: &EquipmentRulesConfig,
    recycle_money_bonus_pct: i32,
    rng: &mut R,
) -> RecycleSummary {
    let mut sum = RecycleSummary::default();
    let bonus_mult = 1.0 + (recycle_money_bonus_pct.max(0) as f64) / 100.0;
    for &tier in tiers {
        let Some(y) = eq_cfg.recycle_yields.get(&tier) else {
            continue;
        };
        sum.recycled_count += 1;
        let money = ((y.money as f64) * bonus_mult).round() as u64;
        sum.money_gained = sum.money_gained.saturating_add(money);
        sum.numen_gained = sum.numen_gained.saturating_add(y.numen);
        if y.gem_shard_chance > 0.0 && rng.gen::<f64>() < y.gem_shard_chance {
            sum.enhance_gem_shards = sum.enhance_gem_shards.saturating_add(1);
        }
    }
    sum
}

/// Recycle a batch of equipment items into 「钱」 + 元神 + optional shards.
pub fn recycle_equipment_batch<R: Rng + ?Sized>(
    items: &[V3EquipmentItem],
    eq_cfg: &EquipmentRulesConfig,
    recycle_money_bonus_pct: i32,
    rng: &mut R,
) -> RecycleSummary {
    let tiers: Vec<EquipTier> = items.iter().map(|i| i.tier).collect();
    recycle_tiers_batch(&tiers, eq_cfg, recycle_money_bonus_pct, rng)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TempEnchantReceipt {
    pub direction_id: String,
    pub mob_material: String,
    pub mob_material_spent: u32,
    pub gather_material: String,
    pub gather_material_spent: u32,
    pub money_spent: u64,
    pub expires_at_ms: u64,
}

/// The 24 h enchantment `direction_id` for a piece of `tier`, and what it
/// costs; an error when the money or materials do not cover it.
pub fn price_temp_enchant(
    tier: EquipTier,
    direction_id: &str,
    now_ms: u64,
    eq_cfg: &EquipmentRulesConfig,
    available_money: u64,
    available_mob_mat: u32,
    available_gather_mat: u32,
) -> Result<(V3TempEnchant, TempEnchantReceipt), String> {
    let ec = &eq_cfg.temporary_enchant;
    let dir = ec
        .directions
        .iter()
        .find(|d| d.id == direction_id)
        .ok_or_else(|| crate::tr!(fmt "未知附魔方向「{direction_id}」"))?;
    let cost = ec
        .tier_costs
        .get(&tier)
        .ok_or_else(|| crate::tr!("该品阶未配置附魔消耗").to_string())?;
    if available_money < cost.money_cost {
        return Err(crate::tr!("钱不足，附魔需要 {} 钱", cost.money_cost));
    }
    if available_mob_mat < cost.mob_material_count {
        return Err(crate::tr!(
            "华东怪材不足，需要「{}」×{}",
            dir.mob_material, cost.mob_material_count
        ));
    }
    if available_gather_mat < cost.gather_material_count {
        return Err(crate::tr!(
            "华东采集材料不足，需要「{}」×{}",
            dir.gather_material, cost.gather_material_count
        ));
    }
    let expires_at_ms = now_ms.saturating_add(ec.duration_seconds.saturating_mul(1_000));
    let val = dir.tier_values[tier.index()];
    let enchant = V3TempEnchant {
        direction_id: dir.id.clone(),
        label: dir.label.clone(),
        value: val,
        unit: dir.unit.clone(),
        expires_at_ms,
    };
    let receipt = TempEnchantReceipt {
        direction_id: dir.id.clone(),
        mob_material: dir.mob_material.clone(),
        mob_material_spent: cost.mob_material_count,
        gather_material: dir.gather_material.clone(),
        gather_material_spent: cost.gather_material_count,
        money_spent: cost.money_cost,
        expires_at_ms,
    };
    Ok((enchant, receipt))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v3::config::V3ConfigBundle;
    use rand::rngs::SmallRng;
    use rand::SeedableRng;
    use std::path::PathBuf;

    fn load_cfg() -> V3ConfigBundle {
        V3ConfigBundle::load_from_dir(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3"),
        )
        .unwrap()
    }

    #[test]
    fn mortal_can_roll_gold_affixes_and_divine_always_has_gold() {
        let cfg = load_cfg();
        let mut rng = SmallRng::seed_from_u64(42);
        let mut mortal_golds = 0usize;
        for _ in 0..2000 {
            let aff = roll_affixes_for_tier(
                EquipTier::Mortal,
                1.0,
                &cfg.equipment_rules,
                &cfg.dynamic_rates,
                &mut rng,
            );
            if aff.iter().any(|a| a.is_gold) {
                mortal_golds += 1;
            }
        }
        assert!(mortal_golds > 5, "凡器 must be able to roll gold affixes");

        for _ in 0..50 {
            let aff = roll_affixes_for_tier(
                EquipTier::Divine,
                1.0,
                &cfg.equipment_rules,
                &cfg.dynamic_rates,
                &mut rng,
            );
            assert!(aff.len() >= 3);
            assert!(aff.iter().any(|a| a.is_gold), "神器 must guarantee >=1 gold");
        }
    }

    #[test]
    fn filter_keeps_gold_mortal_and_recycles_junk() {
        let cfg = load_cfg();
        let mut rng = SmallRng::seed_from_u64(7);
        let rule = EquipFilterRule {
            auto_recycle_enabled: true,
            min_affix_count: 3,
            min_gold_affixes: 1,
            keep_if_any_affix_ids: vec!["lifesteal".into()],
            always_keep_min_tier: EquipTier::Immortal,
            ..Default::default()
        };
        let gold_mortal = V3EquipmentItem {
            item_uid: 1,
            name: "青铜剑".into(),
            slot_kind: 7,
            tier: EquipTier::Mortal,
            level: 30,
            enhance_stars: 0,
            affixes: vec![V3Affix {
                id: "attack_pct".into(),
                label: "攻击百分比".into(),
                value: 10,
                unit: "%".into(),
                is_gold: true,
            }],
            temp_enchant: None,
        };
        let junk_mortal = V3EquipmentItem {
            item_uid: 2,
            name: "铁剑".into(),
            slot_kind: 7,
            tier: EquipTier::Mortal,
            level: 30,
            enhance_stars: 0,
            affixes: vec![V3Affix {
                id: "defense_pct".into(),
                label: "防御百分比".into(),
                value: 2,
                unit: "%".into(),
                is_gold: false,
            }],
            temp_enchant: None,
        };
        assert!(should_keep_equipment(&gold_mortal, &rule));
        assert!(!should_keep_equipment(&junk_mortal, &rule));

        let rec = recycle_equipment_batch(&[junk_mortal], &cfg.equipment_rules, 0, &mut rng);
        assert_eq!(rec.money_gained, 120);
        assert_eq!(rec.numen_gained, 1);
    }

    #[test]
    fn temp_enchant_lasts_24h_and_rejects_stacking() {
        let cfg = load_cfg();
        let now_ms = 1_700_000_000_000_u64;
        let mut item = V3EquipmentItem {
            item_uid: 100,
            name: "太古神剑".into(),
            slot_kind: 7,
            tier: EquipTier::Divine,
            level: 80,
            enhance_stars: 0,
            affixes: vec![],
            temp_enchant: None,
        };
        let rules = &cfg.equipment_rules;
        let price = |money| {
            price_temp_enchant(EquipTier::Divine, "breaker", now_ms, rules, money, 200, 120)
        };
        let (enchant, receipt) = price(1_000_000).expect("enough of everything");
        assert_eq!(receipt.money_spent, 800_000);
        assert_eq!(receipt.expires_at_ms, now_ms + 86_400 * 1_000);
        item.temp_enchant = Some(enchant);
        assert!(item.has_active_enchant(now_ms + 3_600_000));
        assert!(!item.has_active_enchant(now_ms + 86_400 * 1_000));
        assert!(price(799_999).is_err());
    }

    #[test]
    fn white_and_trash_mobs_have_nonzero_divine_jackpot_and_million_buff_pills_configured() {
        let cfg = load_cfg();
        for key in ["east_normal", "central_normal", "central_blue_elite", "central_red_elite"] {
            let tbl = &cfg.equipment_rules.monster_drop_tables[key];
            assert!(
                tbl.tier_weights.get(&EquipTier::Divine).copied().unwrap_or(0) > 0,
                "{key} must allow rare divine jackpot drops"
            );
        }
        // Verify east_normal white mob can genuinely drop EquipTier::Divine over large sample.
        let mut rng = SmallRng::seed_from_u64(2026);
        let east_weights = &cfg.equipment_rules.monster_drop_tables["east_normal"].tier_weights;
        let divines = (0..200_000)
            .filter(|_| pick_weighted_tier(east_weights, &mut rng) == Some(EquipTier::Divine))
            .count();
        assert!(divines > 0, "east_normal should roll divine jackpot in 200k equip drops");

        // Verify base 五行符纸 are high-markup emergency fallback in 藏珍阁,
        // directional 五行金/木/水/火/土之符 are player-crafted only in economy_cycle,
        // and 4 combat-doubling pills are >= 1,000,000 钱 emergency markup + player-craftable.
        for talisman in ["五行驯化符", "五行随机符", "五行反转符", "五行归元符"] {
            assert!(cfg.utility_shop_item(talisman).is_some(), "missing {talisman}");
        }
        for directional in ["五行金之符", "五行木之符", "五行水之符", "五行火之符", "五行土之符"] {
            assert!(
                cfg.utility_shop_item(directional).is_none(),
                "{directional} must be player-crafted only, not sold in NPC shop"
            );
            assert!(
                cfg.economy_cycle.alchemy_recipe(directional).is_some(),
                "missing player craft recipe for {directional}"
            );
        }
        for pill in ["钢体丹", "强命丹", "聚力丹", "嗜血丹"] {
            let entry = cfg.utility_shop_item(pill).expect("missing combat pill");
            assert!(entry.price >= 1_000_000, "{pill} must be >= 1,000,000 钱");
            assert!(
                cfg.economy_cycle.alchemy_recipe(pill).is_some(),
                "missing player craft recipe for {pill}"
            );
        }
    }

    #[test]
    fn composable_equip_filter_supports_or_and_slot_level_affix_modifiers_and_safety_locks() {
        let weapon = V3EquipmentItem {
            item_uid: 10,
            name: "龙渊青锋剑".into(),
            slot_kind: 7,
            tier: EquipTier::Treasure,
            level: 70,
            enhance_stars: 0,
            affixes: vec![
                V3Affix {
                    id: "lifesteal".into(),
                    label: "攻击吸血".into(),
                    value: 6,
                    unit: "%".into(),
                    is_gold: true,
                },
                V3Affix {
                    id: "crit_rate".into(),
                    label: "暴击率".into(),
                    value: 3,
                    unit: "%".into(),
                    is_gold: false,
                },
            ],
            temp_enchant: None,
        };

        // 1. AND mode: must match Treasure tier + Weapon slot + level>=60 + both lifesteal & crit_rate!
        let and_rule = EquipFilterRule {
            match_mode: 1,
            tier_mask: TIER_MASK_EXPLICIT | (1 << 2), // Treasure only
            slot_mask: 1 << 0,                        // Weapon only
            min_level: 60,
            min_affix_count: 2,
            min_gold_affixes: 1,
            affix_mask: canonical_affix_bit("lifesteal").unwrap()
                | canonical_affix_bit("crit_rate").unwrap(),
            affix_match_all: true,
            affix_require_gold: false,
            protect_enchanted: true,
            protect_enhanced: true,
            ..Default::default()
        };
        assert!(should_keep_equipment(&weapon, &and_rule));

        // 2. Require gold on BOTH checked affixes -> fails because crit_rate is non-gold!
        let mut gold_only_rule = and_rule.clone();
        gold_only_rule.affix_require_gold = true;
        assert!(!should_keep_equipment(&weapon, &gold_only_rule));

        // 3. Slot pre-gate rejects weapon when only Head slot (bit 1) is allowed.
        let mut head_only = and_rule.clone();
        head_only.slot_mask = 1 << 1;
        assert!(!should_keep_equipment(&weapon, &head_only));

        // 4. Min level pre-gate rejects Lv70 weapon when min_level == 80.
        let mut lv80 = and_rule.clone();
        lv80.min_level = 80;
        assert!(!should_keep_equipment(&weapon, &lv80));

        // 5. Safety lock protects enhanced gear even when it fails all criteria!
        let mut enhanced_junk = weapon.clone();
        enhanced_junk.enhance_stars = 5;
        assert!(should_keep_equipment(&enhanced_junk, &lv80));
        let mut unprotected = lv80.clone();
        unprotected.protect_enhanced = false;
        assert!(!should_keep_equipment(&enhanced_junk, &unprotected));

        // 6. Explicitly unchecking all 5 tiers keeps purely by wanted gold affix.
        let affix_only = EquipFilterRule {
            match_mode: 0,
            tier_mask: TIER_MASK_EXPLICIT, // all 5 tiers unchecked!
            min_affix_count: 0,
            min_gold_affixes: 0,
            affix_mask: canonical_affix_bit("lifesteal").unwrap(),
            affix_require_gold: true,
            ..Default::default()
        };
        assert!(should_keep_equipment(&weapon, &affix_only));
        let mut non_gold_ls = weapon.clone();
        non_gold_ls.affixes[0].is_gold = false;
        assert!(!should_keep_equipment(&non_gold_ls, &affix_only));
    }

    #[test]
    fn canonical_item_kind_bit_maps_all_seven_slots_and_filters_bag_slots() {
        // ItemSlot::kind: 0=头盔, 1=项链, 2=戒指, 3=护腕, 4=衣服, 5=靴子, 6=武器
        // Filter slot_mask bits: 0=武器, 1=头盔, 2=项链, 3=衣服, 4=护腕, 5=戒指, 6=靴子
        let expected: [(u8, u16); 7] = [
            (6, 1 << 0), // 武器
            (0, 1 << 1), // 头盔
            (1, 1 << 2), // 项链
            (4, 1 << 3), // 衣服
            (3, 1 << 4), // 护腕
            (2, 1 << 5), // 戒指
            (5, 1 << 6), // 靴子
        ];
        let mut combined = 0u16;
        for (kind, bit) in expected {
            assert_eq!(canonical_item_kind_bit(kind), bit, "slot kind {kind}");
            combined |= bit;
            let rule = EquipFilterRule {
                tier_mask: TIER_MASK_EXPLICIT | ALL_TIERS_MASK,
                slot_mask: bit,
                min_level: 50,
                ..Default::default()
            };
            let mut slot = crate::models::ItemSlot {
                kind,
                item_class: 2,
                ..Default::default()
            };
            assert!(should_keep_bag_slot(&slot, 60, 1_000, &rule));
            assert!(!should_keep_bag_slot(&slot, 40, 1_000, &rule));
            slot.kind = (kind + 1) % 7;
            assert!(!should_keep_bag_slot(&slot, 60, 1_000, &rule));
        }
        assert_eq!(combined, ALL_SLOTS_MASK);
        assert_eq!(canonical_item_kind_bit(7), 0);
        assert_eq!(canonical_item_kind_bit(10), 0);

        // Safety locks: bound, inlaid, refined, active 24h enchant, enhanced.
        let strict_reject = EquipFilterRule {
            tier_mask: TIER_MASK_EXPLICIT,
            min_affix_count: 0,
            min_gold_affixes: 0,
            protect_enchanted: true,
            protect_enhanced: true,
            ..Default::default()
        };
        let mut slot = crate::models::ItemSlot {
            kind: 6,
            item_class: 0,
            ..Default::default()
        };
        assert!(!should_keep_bag_slot(&slot, 50, 1_000, &strict_reject));
        slot.v3_enchant_expires_ms = 2_000;
        assert!(should_keep_bag_slot(&slot, 50, 1_000, &strict_reject));
        assert!(!should_keep_bag_slot(&slot, 50, 3_000, &strict_reject));
        slot.v3_enchant_expires_ms = 0;
        slot.bound = true;
        assert!(should_keep_bag_slot(&slot, 50, 1_000, &strict_reject));
    }
}
