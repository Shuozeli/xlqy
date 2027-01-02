//! XLQY 3.0 Living Economy Loop (`data/v3/economy_cycle.json`):
//! 1. Tiered T1..T5 gathering/mining/peeling/combat materials (different level
//!    tiers yield distinct raw items).
//! 2. Instant Seawater-Filter Purification (「灵气滤鼎」): turns low-tier raw
//!    materials + 藏珍阁 catalyst into higher-tier concentrates (with 12% crit
//!    double) AND guaranteed byproduct 「灵砂」 (like freshwater + salt).
//! 3. Player Alchemy / Pharmacy / Talismans / Repair Kit crafting across 6 tracks
//!    (cheaper than 藏珍阁 emergency markup; top-tier pills & repair kits are
//!    player-crafted only).
//! 4. 0-Money Pure-Material Equipment Repair: convenient one-click repair that
//!    consumes the matching `T1..T5 修器包` first and seamlessly falls back to
//!    equivalent raw materials without spending 「钱」.
//! 5. Per-Character Daily Output Caps on Category-C core progression assets
//!    (`强化宝石`, `强化符`, `坐骑符`, `天兽令`).

use rand::Rng;
use serde::{Deserialize, Serialize};

use super::config::EquipTier;

/// Storage abstraction for 灵气滤鼎, 丹器合成, and 材料精修 over `world.bag`.
pub trait V3ItemStore {
    fn count_item(&self, name: &str) -> u64;
    fn consume_item(&mut self, name: &str, count: u64) -> bool;
    fn add_item(&mut self, name: &str, count: u64) -> Result<(), String>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EconomyCycleConfig {
    pub schema_version: u32,
    pub material_tiers: Vec<MaterialTierDef>,
    pub filter_purify: FilterPurifyConfig,
    pub alchemy_recipes: Vec<AlchemyRecipeDef>,
    pub material_repair: MaterialRepairConfig,
    pub daily_core_caps: DailyCoreCapsConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialTierDef {
    pub tier: u8,
    pub label: String,
    pub mining: Vec<String>,
    pub gathering: Vec<String>,
    pub peeling: Vec<String>,
    pub combat_exclusive: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterPurifyConfig {
    pub instant: bool,
    pub catalyst_item: String,
    pub crit_double_chance: f64,
    pub recipes: Vec<FilterPurifyRecipe>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterPurifyRecipe {
    pub id: String,
    pub family: String,
    pub label: String,
    pub from_tier: u8,
    pub to_tier: u8,
    pub input_item: String,
    pub input_count: u64,
    pub catalyst_count: u64,
    #[serde(default)]
    pub money_fee: u64,
    #[serde(default)]
    pub extra_combat_item: Option<String>,
    #[serde(default)]
    pub extra_combat_count: u64,
    pub output_item: String,
    pub output_count: u64,
    #[serde(default)]
    pub byproduct_sand: String,
    #[serde(default)]
    pub byproduct_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipeIngredient {
    pub item: String,
    pub count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlchemyRecipeDef {
    pub id: String,
    pub track: String,
    pub tier: u8,
    pub output_item: String,
    pub output_count: u64,
    pub effect_summary: String,
    pub player_only: bool,
    #[serde(default)]
    pub npc_reference_price: Option<u64>,
    #[serde(default)]
    pub money_fee: u64,
    pub ingredients: Vec<RecipeIngredient>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialRepairConfig {
    pub money_cost_enabled: bool,
    pub allow_raw_material_fallback: bool,
    /// While repairs cost 「钱」, a kit is spent only on an item worn down to
    /// this share of its durability or below.
    pub kit_max_wear_percent: u8,
    pub by_tier: Vec<TierMaterialRepairRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TierMaterialRepairRule {
    pub tier: EquipTier,
    pub kit_item: String,
    pub kit_count: u64,
    pub fallback_materials: Vec<RecipeIngredient>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyCoreCapsConfig {
    pub scope: String,
    pub enhance_gem_field_cap: u32,
    pub enhance_talisman_field_cap: u32,
    pub mount_talisman_field_cap: u32,
    pub beast_token_daily_cap: u32,
}

impl EconomyCycleConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.material_tiers.len() < 5 {
            return Err("economy_cycle.material_tiers must define T1..T5".into());
        }
        if self.filter_purify.catalyst_item.trim().is_empty()
            || self.filter_purify.recipes.is_empty()
        {
            return Err("economy_cycle.filter_purify must define catalyst_item and recipes".into());
        }
        if self.material_repair.kit_max_wear_percent > 100 {
            return Err("economy_cycle.material_repair.kit_max_wear_percent is above 100".into());
        }
        if self.alchemy_recipes.is_empty() {
            return Err("economy_cycle.alchemy_recipes must not be empty".into());
        }
        if self.material_repair.by_tier.len() < 5 {
            return Err("economy_cycle.material_repair.by_tier must cover all 5 tiers".into());
        }
        let c = &self.daily_core_caps;
        if c.enhance_gem_field_cap == 0
            || c.enhance_talisman_field_cap == 0
            || c.mount_talisman_field_cap == 0
            || c.beast_token_daily_cap == 0
        {
            return Err("economy_cycle.daily_core_caps values must be > 0".into());
        }
        Ok(())
    }

    pub fn filter_recipe(&self, id: &str) -> Option<&FilterPurifyRecipe> {
        self.filter_purify.recipes.iter().find(|r| r.id == id)
    }

    pub fn alchemy_recipe(&self, id: &str) -> Option<&AlchemyRecipeDef> {
        self.alchemy_recipes
            .iter()
            .find(|r| r.id == id || r.output_item == id)
    }

    pub fn repair_rule(&self, tier: EquipTier) -> Option<&TierMaterialRepairRule> {
        self.material_repair.by_tier.iter().find(|r| r.tier == tier)
    }
}

// ---------------------------------------------------------------------------
// 1. Instant 「灵气滤鼎」 Seawater-Filter Purification
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterPurifyOutcome {
    pub recipe_id: String,
    pub batches_done: u64,
    pub output_item: String,
    pub output_gained: u64,
    pub crit_procs: u64,
    pub byproduct_sand: String,
    pub byproduct_gained: u64,
    pub money_spent: u64,
}

pub fn execute_filter_purify<S: V3ItemStore + ?Sized, R: Rng + ?Sized>(
    store: &mut S,
    recipe_id: &str,
    requested_batches: u64,
    cfg: &EconomyCycleConfig,
    rng: &mut R,
) -> Result<FilterPurifyOutcome, String> {
    let mut unlimited = u64::MAX;
    execute_filter_purify_with_money(
        store,
        &mut unlimited,
        recipe_id,
        requested_batches,
        cfg,
        rng,
    )
}

pub fn execute_filter_purify_with_money<S: V3ItemStore + ?Sized, R: Rng + ?Sized>(
    store: &mut S,
    player_money: &mut u64,
    recipe_id: &str,
    requested_batches: u64,
    cfg: &EconomyCycleConfig,
    rng: &mut R,
) -> Result<FilterPurifyOutcome, String> {
    let recipe = cfg
        .filter_recipe(recipe_id)
        .ok_or_else(|| crate::tr!(fmt "未找到提纯配方「{recipe_id}」"))?;
    let max_by_input = store.count_item(&recipe.input_item) / recipe.input_count.max(1);
    let max_by_cat = if recipe.catalyst_count > 0 {
        store.count_item(&cfg.filter_purify.catalyst_item) / recipe.catalyst_count
    } else {
        u64::MAX
    };
    let max_by_extra = match (&recipe.extra_combat_item, recipe.extra_combat_count) {
        (Some(extra), cnt) if cnt > 0 => store.count_item(extra) / cnt,
        _ => u64::MAX,
    };
    let max_by_money = if recipe.money_fee > 0 {
        *player_money / recipe.money_fee
    } else {
        u64::MAX
    };
    let max_possible = max_by_input
        .min(max_by_cat)
        .min(max_by_extra)
        .min(max_by_money);
    // `requested_batches == 0` means "filter all possible" (全部提纯).
    let batches = if requested_batches == 0 {
        max_possible
    } else {
        requested_batches
    };
    if batches == 0 || max_possible < batches {
        let mut missing = Vec::new();
        let need_in = recipe.input_count.saturating_mul(batches.max(1));
        if store.count_item(&recipe.input_item) < need_in {
            missing.push(format!("{}×{}", recipe.input_item, need_in));
        }
        let need_cat = recipe.catalyst_count.saturating_mul(batches.max(1));
        if need_cat > 0 && store.count_item(&cfg.filter_purify.catalyst_item) < need_cat {
            missing.push(format!("{}×{}", cfg.filter_purify.catalyst_item, need_cat));
        }
        if let (Some(extra), cnt) = (&recipe.extra_combat_item, recipe.extra_combat_count) {
            let need_ex = cnt.saturating_mul(batches.max(1));
            if need_ex > 0 && store.count_item(extra) < need_ex {
                missing.push(format!("{extra}×{need_ex}"));
            }
        }
        let need_money = recipe.money_fee.saturating_mul(batches.max(1));
        if need_money > 0 && *player_money < need_money {
            missing.push(crate::tr!("{}钱", crate::v3::currency::format_money_zh(need_money)));
        }
        return Err(crate::tr!("提纯/凝炼资源不足，需要：{}", missing.join("、")));
    }

    // Deduct inputs atomically.
    let money_spent = recipe.money_fee.saturating_mul(batches);
    if money_spent > 0 {
        *player_money = player_money.saturating_sub(money_spent);
    }
    store.consume_item(&recipe.input_item, recipe.input_count * batches);
    if recipe.catalyst_count > 0 {
        store.consume_item(
            &cfg.filter_purify.catalyst_item,
            recipe.catalyst_count * batches,
        );
    }
    if let (Some(extra), cnt) = (&recipe.extra_combat_item, recipe.extra_combat_count) {
        if cnt > 0 {
            store.consume_item(extra, cnt * batches);
        }
    }

    // Roll 12% crit-double per batch + guaranteed 灵砂 byproduct (when configured).
    let mut crit_procs = 0u64;
    for _ in 0..batches {
        if rng.gen::<f64>() < cfg.filter_purify.crit_double_chance {
            crit_procs += 1;
        }
    }
    let output_gained = recipe
        .output_count
        .saturating_mul(batches.saturating_add(crit_procs));
    let byproduct_gained = recipe.byproduct_count.saturating_mul(batches);
    store.add_item(&recipe.output_item, output_gained)?;
    if byproduct_gained > 0 && !recipe.byproduct_sand.is_empty() {
        store.add_item(&recipe.byproduct_sand, byproduct_gained)?;
    }

    Ok(FilterPurifyOutcome {
        recipe_id: recipe.id.clone(),
        batches_done: batches,
        output_item: recipe.output_item.clone(),
        output_gained,
        crit_procs,
        byproduct_sand: recipe.byproduct_sand.clone(),
        byproduct_gained,
        money_spent,
    })
}

// ---------------------------------------------------------------------------
// 2. Player Alchemy / Pharmacy / Talismans / Repair Kit Crafting
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlchemyCraftOutcome {
    pub recipe_id: String,
    pub output_item: String,
    pub output_gained: u64,
    pub money_spent: u64,
}

pub fn execute_alchemy_craft<S: V3ItemStore + ?Sized>(
    store: &mut S,
    player_money: &mut u64,
    recipe_id: &str,
    batches: u64,
    cfg: &EconomyCycleConfig,
) -> Result<AlchemyCraftOutcome, String> {
    let recipe = cfg
        .alchemy_recipe(recipe_id)
        .ok_or_else(|| crate::tr!(fmt "未找到合成配方「{recipe_id}」"))?;
    let batches = batches.max(1);
    let total_fee = recipe.money_fee.saturating_mul(batches);
    if *player_money < total_fee {
        return Err(crate::tr!(
            "炼制催化费不足（需要 {} 钱）",
            super::currency::format_money_zh(total_fee)
        ));
    }
    let mut missing = Vec::new();
    for ing in &recipe.ingredients {
        let need = ing.count.saturating_mul(batches);
        if store.count_item(&ing.item) < need {
            missing.push(format!("{}×{}", ing.item, need));
        }
    }
    if !missing.is_empty() {
        return Err(crate::tr!("合成材料不足，缺少：{}", missing.join("、")));
    }

    *player_money -= total_fee;
    for ing in &recipe.ingredients {
        store.consume_item(&ing.item, ing.count.saturating_mul(batches));
    }
    let gained = recipe.output_count.saturating_mul(batches);
    store.add_item(&recipe.output_item, gained)?;

    Ok(AlchemyCraftOutcome {
        recipe_id: recipe.id.clone(),
        output_item: recipe.output_item.clone(),
        output_gained: gained,
        money_spent: total_fee,
    })
}

// ---------------------------------------------------------------------------
// 3. 0-Money Pure-Material Equipment Repair (Kit First -> Raw Fallback)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterialRepairOutcome {
    pub tier: EquipTier,
    pub used_kit: Option<(String, u64)>,
    pub used_raw: Vec<(String, u64)>,
    pub money_spent: u64,
}

pub fn execute_material_repair_tier<S: V3ItemStore + ?Sized>(
    store: &mut S,
    tier: EquipTier,
    cfg: &EconomyCycleConfig,
) -> Result<MaterialRepairOutcome, String> {
    let rule = cfg
        .repair_rule(tier)
        .ok_or_else(|| crate::tr!("未配置该品阶材料维修规则").to_string())?;
    // 1. Prefer the matching player-crafted 修器包 for maximum convenience!
    if store.count_item(&rule.kit_item) >= rule.kit_count {
        store.consume_item(&rule.kit_item, rule.kit_count);
        return Ok(MaterialRepairOutcome {
            tier,
            used_kit: Some((rule.kit_item.clone(), rule.kit_count)),
            used_raw: Vec::new(),
            money_spent: 0,
        });
    }
    // 2. Seamlessly fall back to raw materials in the bag (0 money spent!).
    if cfg.material_repair.allow_raw_material_fallback {
        let can_raw = rule
            .fallback_materials
            .iter()
            .all(|ing| store.count_item(&ing.item) >= ing.count);
        if can_raw {
            let mut used = Vec::with_capacity(rule.fallback_materials.len());
            for ing in &rule.fallback_materials {
                store.consume_item(&ing.item, ing.count);
                used.push((ing.item.clone(), ing.count));
            }
            return Ok(MaterialRepairOutcome {
                tier,
                used_kit: None,
                used_raw: used,
                money_spent: 0,
            });
        }
    }
    let raw_hint: Vec<String> = rule
        .fallback_materials
        .iter()
        .map(|i| format!("{}×{}", i.item, i.count))
        .collect();
    Err(crate::tr!(
        "维修材料不足（0钱维修）：需「{}×{}」或散料「{}」",
        rule.kit_item,
        rule.kit_count,
        raw_hint.join(" + ")
    ))
}

// ---------------------------------------------------------------------------
// 4. Per-Character Daily Core Asset Output Caps (Category C)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DailyCoreCapKind {
    EnhanceGem,
    EnhanceTalisman,
    MountTalisman,
    BeastToken,
}

impl DailyCoreCapKind {
    pub const ALL: [Self; 4] = [
        Self::EnhanceGem,
        Self::BeastToken,
        Self::EnhanceTalisman,
        Self::MountTalisman,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::EnhanceGem => "enhance_gem",
            Self::EnhanceTalisman => "enhance_talisman",
            Self::MountTalisman => "mount_talisman",
            Self::BeastToken => "beast_token",
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::EnhanceGem => crate::tr!("强化宝石(野外)"),
            Self::EnhanceTalisman => crate::tr!("强化幸运/灵符"),
            Self::MountTalisman => crate::tr!("坐骑升级/炼神符"),
            Self::BeastToken => crate::tr!("天兽令(常规)"),
        }
    }

    pub fn limit(self, cfg: &DailyCoreCapsConfig) -> u32 {
        match self {
            Self::EnhanceGem => cfg.enhance_gem_field_cap,
            Self::EnhanceTalisman => cfg.enhance_talisman_field_cap,
            Self::MountTalisman => cfg.mount_talisman_field_cap,
            Self::BeastToken => cfg.beast_token_daily_cap,
        }
    }
}

/// UTC+8 calendar day index for per-character daily resets (00:00 Beijing time).
pub fn day_key_utc8(now_ms: u64) -> u64 {
    now_ms.saturating_add(8 * 3_600 * 1_000) / 86_400_000
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyCoreCapTracker {
    pub day_key: u64,
    pub enhance_gems: u32,
    pub enhance_talismans: u32,
    pub mount_talismans: u32,
    pub beast_tokens: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DailyCapStatusRow {
    pub key: String,
    pub label: String,
    pub used: u32,
    pub limit: u32,
}

impl DailyCoreCapTracker {
    pub fn ensure_day(&mut self, now_ms: u64) {
        let today = day_key_utc8(now_ms);
        if self.day_key != today {
            *self = Self {
                day_key: today,
                ..Self::default()
            };
        }
    }

    fn counter_mut(&mut self, kind: DailyCoreCapKind) -> &mut u32 {
        match kind {
            DailyCoreCapKind::EnhanceGem => &mut self.enhance_gems,
            DailyCoreCapKind::EnhanceTalisman => &mut self.enhance_talismans,
            DailyCoreCapKind::MountTalisman => &mut self.mount_talismans,
            DailyCoreCapKind::BeastToken => &mut self.beast_tokens,
        }
    }

    pub fn used(&self, now_ms: u64, kind: DailyCoreCapKind) -> u32 {
        if self.day_key != day_key_utc8(now_ms) {
            return 0;
        }
        match kind {
            DailyCoreCapKind::EnhanceGem => self.enhance_gems,
            DailyCoreCapKind::EnhanceTalisman => self.enhance_talismans,
            DailyCoreCapKind::MountTalisman => self.mount_talismans,
            DailyCoreCapKind::BeastToken => self.beast_tokens,
        }
    }

    /// Claim up to `wanted` units against the per-character daily cap.
    /// Returns `(granted, capped_amount)`.
    pub fn claim(
        &mut self,
        now_ms: u64,
        kind: DailyCoreCapKind,
        wanted: u32,
        cfg: &DailyCoreCapsConfig,
    ) -> (u32, u32) {
        self.ensure_day(now_ms);
        let limit = kind.limit(cfg);
        let slot = self.counter_mut(kind);
        let remaining = limit.saturating_sub(*slot);
        let granted = wanted.min(remaining);
        *slot = slot.saturating_add(granted);
        (granted, wanted.saturating_sub(granted))
    }

    pub fn status_rows(
        &self,
        now_ms: u64,
        cfg: &DailyCoreCapsConfig,
    ) -> Vec<DailyCapStatusRow> {
        DailyCoreCapKind::ALL
            .into_iter()
            .map(|k| DailyCapStatusRow {
                key: k.key().to_string(),
                label: k.label_zh().to_string(),
                used: self.used(now_ms, k),
                limit: k.limit(cfg),
            })
            .collect()
    }
}

/// Classify whether a rare dropped consumable counts toward a Category-C daily cap.
pub fn cap_kind_for_rare_consumable(item_name: &str) -> Option<DailyCoreCapKind> {
    match item_name {
        "强化幸运符" | "强化灵符" | "认主符" => Some(DailyCoreCapKind::EnhanceTalisman),
        "70级坐骑升级符" | "坐骑炼神符" => Some(DailyCoreCapKind::MountTalisman),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v3::config::V3ConfigBundle;
    use rand::rngs::SmallRng;
    use rand::SeedableRng;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    #[derive(Default)]
    struct TestItemStore(BTreeMap<String, u64>);

    impl V3ItemStore for TestItemStore {
        fn count_item(&self, name: &str) -> u64 {
            self.0.get(name).copied().unwrap_or(0)
        }
        fn consume_item(&mut self, name: &str, count: u64) -> bool {
            let cur = self.count_item(name);
            if cur < count {
                return false;
            }
            if cur == count {
                self.0.remove(name);
            } else {
                self.0.insert(name.to_owned(), cur - count);
            }
            true
        }
        fn add_item(&mut self, name: &str, count: u64) -> Result<(), String> {
            *self.0.entry(name.to_owned()).or_insert(0) += count;
            Ok(())
        }
    }

    fn load_cfg() -> V3ConfigBundle {
        V3ConfigBundle::load_from_dir(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3"),
        )
        .unwrap()
    }

    #[test]
    fn filter_purify_turns_low_tier_into_higher_tier_plus_sand_and_crits() {
        let cfg = load_cfg();
        let mut bag = TestItemStore::default();
        bag.add_item("铁矿石", 50).unwrap();
        bag.add_item("滤鼎催化液", 10).unwrap();

        let mut rng = SmallRng::seed_from_u64(42);
        let out = execute_filter_purify(&mut bag, "ore_1_2", 10, &cfg.economy_cycle, &mut rng)
            .expect("filter purify succeeds");
        assert_eq!(out.batches_done, 10);
        assert_eq!(out.output_item, "寒铁矿");
        assert!(out.output_gained >= 10);
        assert_eq!(out.byproduct_sand, "凡阶灵砂");
        assert_eq!(out.byproduct_gained, 10);
        assert_eq!(bag.count_item("铁矿石"), 0);
        assert_eq!(bag.count_item("滤鼎催化液"), 0);
        assert_eq!(bag.count_item("寒铁矿"), out.output_gained);
        assert_eq!(bag.count_item("凡阶灵砂"), 10);

        // Condense surplus 凡阶灵砂 (5:1 + 5,000 money -> 灵阶灵砂)
        let mut money = 20_000u64;
        let cond = execute_filter_purify_with_money(
            &mut bag,
            &mut money,
            "sand_1_2",
            2,
            &cfg.economy_cycle,
            &mut rng,
        )
        .expect("sand 5:1 condensation succeeds");
        assert_eq!(cond.output_item, "灵阶灵砂");
        assert!(cond.output_gained >= 2);
        assert_eq!(cond.byproduct_gained, 0);
        assert_eq!(cond.money_spent, 10_000);
        assert_eq!(money, 10_000);
        assert_eq!(bag.count_item("凡阶灵砂"), 0);
        assert_eq!(bag.count_item("灵阶灵砂"), cond.output_gained);
    }

    #[test]
    fn alchemy_craft_and_zero_money_material_repair_prefer_kit_then_raw_fallback() {
        let cfg = load_cfg();
        assert!(cfg.economy_cycle.material_repair.money_cost_enabled);

        let mut bag = TestItemStore::default();
        bag.add_item("琥珀", 10).unwrap();
        bag.add_item("龙筋", 10).unwrap();
        bag.add_item("神阶灵砂", 10).unwrap();

        let mut money = 100_000u64;
        // Craft 1 batch (= 2 补天修器包) with 0 money spent
        let craft = execute_alchemy_craft(
            &mut bag,
            &mut money,
            "repair_kit_t5",
            1,
            &cfg.economy_cycle,
        )
        .expect("craft T5 repair kit");
        assert_eq!(craft.output_item, "补天修器包");
        assert_eq!(craft.output_gained, 2);
        assert_eq!(money, 100_000);

        // Repair 1: consumes 补天修器包 ×1, 0 money!
        let r1 = execute_material_repair_tier(&mut bag, EquipTier::Divine, &cfg.economy_cycle)
            .expect("repair with kit");
        assert_eq!(r1.used_kit, Some(("补天修器包".into(), 1)));
        assert_eq!(r1.money_spent, 0);

        // Consume second kit, then Repair 3 falls back seamlessly to raw materials!
        let _ = execute_material_repair_tier(&mut bag, EquipTier::Divine, &cfg.economy_cycle)
            .expect("repair with second kit");
        assert_eq!(bag.count_item("补天修器包"), 0);
        let r3 = execute_material_repair_tier(&mut bag, EquipTier::Divine, &cfg.economy_cycle)
            .expect("fallback raw material repair");
        assert!(r3.used_kit.is_none());
        assert_eq!(r3.used_raw.len(), 3);
        assert_eq!(r3.money_spent, 0);
    }

    #[test]
    fn per_character_daily_caps_clamp_core_assets_and_reset_next_day() {
        let cfg = load_cfg();
        let caps = &cfg.economy_cycle.daily_core_caps;
        let mut tracker = DailyCoreCapTracker::default();
        let day1 = 1_760_000_000_000u64;
        let day2 = day1 + 86_400_000;

        let (g1, c1) = tracker.claim(day1, DailyCoreCapKind::EnhanceGem, 6, caps);
        assert_eq!((g1, c1), (6, 0));
        let (g2, c2) = tracker.claim(day1, DailyCoreCapKind::EnhanceGem, 5, caps);
        assert_eq!((g2, c2), (2, 3)); // cap is 8/day
        let (g3, c3) = tracker.claim(day1, DailyCoreCapKind::EnhanceGem, 2, caps);
        assert_eq!((g3, c3), (0, 2));

        // Next day resets cleanly to full quota.
        let (g4, c4) = tracker.claim(day2, DailyCoreCapKind::EnhanceGem, 4, caps);
        assert_eq!((g4, c4), (4, 0));
    }
}
