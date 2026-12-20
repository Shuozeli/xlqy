//! XLQY 3.0 equipment generation, auto-identification, 寻道大千-style drop
//! filtering & one-click recycle, affix-preserving tier upgrade (`仙→神`
//! exclusively via `神器碎片`), and single-item 24h non-stackable enchantment.

use rand::Rng;
use serde::{Deserialize, Serialize};

use super::config::{DynamicRatesConfig, EquipTier, EquipmentRulesConfig};
use super::dynamic_rates::EffectiveDropMultipliers;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct V3Affix {
    pub id: String,
    pub label: String,
    pub value: i32,
    pub unit: String,
    pub is_gold: bool,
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
    pub identified: bool,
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

/// 寻道大千-style player-configured filter rule (persisted server-side).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipFilterRule {
    pub auto_recycle_enabled: bool,
    /// Keep any item whose total affix count >= `min_affix_count` (0 = disabled).
    pub min_affix_count: usize,
    /// Keep any item with at least this many gold affixes (even on 凡器!).
    pub min_gold_affixes: usize,
    /// Keep any item containing ANY of these affix IDs (e.g. `["lifesteal", "hp_regen"]`).
    pub keep_if_any_affix_ids: Vec<String>,
    /// Always keep items at or above this tier (e.g. `EquipTier::Immortal`).
    pub always_keep_min_tier: EquipTier,
}

impl Default for EquipFilterRule {
    fn default() -> Self {
        Self {
            auto_recycle_enabled: false,
            min_affix_count: 3,
            min_gold_affixes: 1,
            keep_if_any_affix_ids: Vec::new(),
            always_keep_min_tier: EquipTier::Immortal,
        }
    }
}

/// Returns `true` if `item` should be KEPT (not recycled) under `rule`.
pub fn should_keep_equipment(item: &V3EquipmentItem, rule: &EquipFilterRule) -> bool {
    if item.tier >= rule.always_keep_min_tier {
        return true;
    }
    if rule.min_gold_affixes > 0 && item.gold_affix_count() >= rule.min_gold_affixes {
        return true;
    }
    if rule.min_affix_count > 0 && item.affixes.len() >= rule.min_affix_count {
        return true;
    }
    if !rule.keep_if_any_affix_ids.is_empty()
        && item
            .affixes
            .iter()
            .any(|a| rule.keep_if_any_affix_ids.iter().any(|wanted| wanted == &a.id))
    {
        return true;
    }
    false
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
        identified: eq_cfg.auto_identify_on_drop,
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

/// Pure-random affix generator from `equipment_rules.json` (no per-map bias).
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
    let pool = &eq_cfg.affix_pool;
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
        let is_gold = (rule.guaranteed_gold && i == 0) || rng.gen::<f64>() < eff_gold;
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
    pub divine_shards: u32,
}

/// Recycle a batch of equipment items into 「钱」 + 元神 + optional shards.
pub fn recycle_equipment_batch<R: Rng + ?Sized>(
    items: &[V3EquipmentItem],
    eq_cfg: &EquipmentRulesConfig,
    recycle_money_bonus_pct: i32,
    rng: &mut R,
) -> RecycleSummary {
    let mut sum = RecycleSummary::default();
    let bonus_mult = 1.0 + (recycle_money_bonus_pct.max(0) as f64) / 100.0;
    for item in items {
        let Some(y) = eq_cfg.recycle_yields.get(&item.tier) else {
            continue;
        };
        sum.recycled_count += 1;
        let money = ((y.money as f64) * bonus_mult).round() as u64;
        sum.money_gained = sum.money_gained.saturating_add(money);
        sum.numen_gained = sum.numen_gained.saturating_add(y.numen);
        sum.divine_shards = sum.divine_shards.saturating_add(y.divine_shards);
        if y.gem_shard_chance > 0.0 && rng.gen::<f64>() < y.gem_shard_chance {
            sum.enhance_gem_shards = sum.enhance_gem_shards.saturating_add(1);
        }
    }
    sum
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TierUpgradeReceipt {
    pub from: EquipTier,
    pub to: EquipTier,
    pub material_name: String,
    pub material_spent: u32,
    pub money_spent: u64,
}

/// Upgrade an equipment piece one tier higher (`凡→法→宝→仙→神`), preserving
/// 100% of its innate affixes. `仙→神` exclusively consumes `神器碎片`.
pub fn upgrade_equipment_tier(
    item: &mut V3EquipmentItem,
    eq_cfg: &EquipmentRulesConfig,
    available_money: u64,
    available_material: u32,
) -> Result<TierUpgradeReceipt, String> {
    let recipe = eq_cfg
        .tier_upgrades
        .iter()
        .find(|r| r.from == item.tier)
        .ok_or_else(|| "该装备已达最高品阶，无法继续升品".to_string())?;
    if available_money < recipe.money_cost {
        return Err(format!("钱不足，升品需要 {} 钱", recipe.money_cost));
    }
    if available_material < recipe.material_count {
        return Err(format!(
            "材料不足，升品需要「{}」×{}",
            recipe.material_name, recipe.material_count
        ));
    }
    item.tier = recipe.to;
    // Innate affixes are preserved intact when recipe.preserve_affixes == true.
    Ok(TierUpgradeReceipt {
        from: recipe.from,
        to: recipe.to,
        material_name: recipe.material_name.clone(),
        material_spent: recipe.material_count,
        money_spent: recipe.money_cost,
    })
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

/// Apply a single-item 24h non-stackable temporary enchantment.
pub fn apply_temp_enchant(
    item: &mut V3EquipmentItem,
    direction_id: &str,
    now_ms: u64,
    eq_cfg: &EquipmentRulesConfig,
    available_money: u64,
    available_mob_mat: u32,
    available_gather_mat: u32,
) -> Result<TempEnchantReceipt, String> {
    let ec = &eq_cfg.temporary_enchant;
    if !ec.allow_stack_duration && item.has_active_enchant(now_ms) {
        return Err("该装备限时附魔尚未到期，不可叠加时长".into());
    }
    let dir = ec
        .directions
        .iter()
        .find(|d| d.id == direction_id)
        .ok_or_else(|| format!("未知附魔方向「{direction_id}」"))?;
    let cost = ec
        .tier_costs
        .get(&item.tier)
        .ok_or_else(|| "该品阶未配置附魔消耗".to_string())?;
    if available_money < cost.money_cost {
        return Err(format!("钱不足，附魔需要 {} 钱", cost.money_cost));
    }
    if available_mob_mat < cost.mob_material_count {
        return Err(format!(
            "华东怪材不足，需要「{}」×{}",
            dir.mob_material, cost.mob_material_count
        ));
    }
    if available_gather_mat < cost.gather_material_count {
        return Err(format!(
            "华东采集材料不足，需要「{}」×{}",
            dir.gather_material, cost.gather_material_count
        ));
    }
    let expires_at_ms = now_ms.saturating_add(ec.duration_seconds.saturating_mul(1_000));
    let val = dir.tier_values[item.tier.index()];
    item.temp_enchant = Some(V3TempEnchant {
        direction_id: dir.id.clone(),
        label: dir.label.clone(),
        value: val,
        unit: dir.unit.clone(),
        expires_at_ms,
    });
    Ok(TempEnchantReceipt {
        direction_id: dir.id.clone(),
        mob_material: dir.mob_material.clone(),
        mob_material_spent: cost.mob_material_count,
        gather_material: dir.gather_material.clone(),
        gather_material_spent: cost.gather_material_count,
        money_spent: cost.money_cost,
        expires_at_ms,
    })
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
        };
        let gold_mortal = V3EquipmentItem {
            item_uid: 1,
            name: "青铜剑".into(),
            slot_kind: 7,
            tier: EquipTier::Mortal,
            level: 30,
            enhance_stars: 0,
            identified: true,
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
            identified: true,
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
        assert_eq!(rec.money_gained, 300);
        assert_eq!(rec.numen_gained, 1);
    }

    #[test]
    fn upgrade_preserves_affixes_and_immortal_to_divine_uses_shards() {
        let cfg = load_cfg();
        let mut item = V3EquipmentItem {
            item_uid: 99,
            name: "神胚剑".into(),
            slot_kind: 7,
            tier: EquipTier::Immortal,
            level: 80,
            enhance_stars: 5,
            identified: true,
            affixes: vec![V3Affix {
                id: "lifesteal".into(),
                label: "攻击吸血".into(),
                value: 6,
                unit: "%".into(),
                is_gold: true,
            }],
            temp_enchant: None,
        };
        let original_affixes = item.affixes.clone();
        let r = upgrade_equipment_tier(&mut item, &cfg.equipment_rules, 2_000_000, 15)
            .expect("upgrade immortal -> divine");
        assert_eq!(r.material_name, "神器碎片");
        assert_eq!(r.material_spent, 15);
        assert_eq!(item.tier, EquipTier::Divine);
        assert_eq!(item.affixes, original_affixes);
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
            identified: true,
            affixes: vec![],
            temp_enchant: None,
        };
        let r = apply_temp_enchant(
            &mut item,
            "breaker",
            now_ms,
            &cfg.equipment_rules,
            1_000_000,
            200,
            120,
        )
        .expect("enchant ok");
        assert_eq!(r.money_spent, 800_000);
        assert_eq!(r.expires_at_ms, now_ms + 86_400 * 1_000);
        // Reject stacking while active.
        assert!(apply_temp_enchant(
            &mut item,
            "breaker",
            now_ms + 3_600_000,
            &cfg.equipment_rules,
            1_000_000,
            200,
            120,
        )
        .is_err());
        // Allowed after 24h expiry.
        assert!(apply_temp_enchant(
            &mut item,
            "breaker",
            now_ms + 86_400 * 1_000,
            &cfg.equipment_rules,
            1_000_000,
            200,
            120,
        )
        .is_ok());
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
}
