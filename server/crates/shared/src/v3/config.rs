//! Strongly-typed schemas and loader/validator for `data/v3/*.json`.
//!
//! All XLQY 3.0 gameplay rules live in these external JSON configs so balance,
//! holidays, prices, map policies, Boss drops, and gacha pools can be tuned
//! and hot-reloaded without recompiling Rust or GDScript.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct V3ConfigBundle {
    pub economy: EconomyConfig,
    pub economy_cycle: super::economy_cycle::EconomyCycleConfig,
    pub map_policy: MapPolicyConfig,
    pub dynamic_rates: DynamicRatesConfig,
    pub equipment_rules: EquipmentRulesConfig,
    pub world_bosses: WorldBossesConfig,
    pub pets_gacha: PetsGachaConfig,
    pub dungeons_dailies: DungeonsDailiesConfig,
    pub titles: super::titles::TitlesConfig,
}

impl V3ConfigBundle {
    pub fn load_from_dir(dir: &Path) -> Result<Self, String> {
        let read = |name: &str| -> Result<String, String> {
            let path = dir.join(name);
            std::fs::read_to_string(&path)
                .map_err(|e| format!("failed to read {}: {e}", path.display()))
        };
        let bundle = Self {
            economy: serde_json::from_str(&read("economy.json")?)
                .map_err(|e| format!("invalid economy.json: {e}"))?,
            economy_cycle: serde_json::from_str(&read("economy_cycle.json")?)
                .map_err(|e| format!("invalid economy_cycle.json: {e}"))?,
            map_policy: serde_json::from_str(&read("map_policy.json")?)
                .map_err(|e| format!("invalid map_policy.json: {e}"))?,
            dynamic_rates: serde_json::from_str(&read("dynamic_rates.json")?)
                .map_err(|e| format!("invalid dynamic_rates.json: {e}"))?,
            equipment_rules: serde_json::from_str(&read("equipment_rules.json")?)
                .map_err(|e| format!("invalid equipment_rules.json: {e}"))?,
            world_bosses: serde_json::from_str(&read("world_bosses.json")?)
                .map_err(|e| format!("invalid world_bosses.json: {e}"))?,
            pets_gacha: serde_json::from_str(&read("pets_gacha.json")?)
                .map_err(|e| format!("invalid pets_gacha.json: {e}"))?,
            dungeons_dailies: serde_json::from_str(&read("dungeons_dailies.json")?)
                .map_err(|e| format!("invalid dungeons_dailies.json: {e}"))?,
            titles: serde_json::from_str(&read("titles.json")?)
                .map_err(|e| format!("invalid titles.json: {e}"))?,
        };
        bundle.validate()?;
        Ok(bundle)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.economy.currency.max_balance == 0
            || self.economy.currency.max_balance > i64::MAX as u64
        {
            return Err("economy.currency.max_balance must be in 1..=i64::MAX".into());
        }
        if self.economy.currency.display_name.trim().is_empty() {
            return Err("economy.currency.display_name must not be empty".into());
        }
        if self.dynamic_rates.luck_tide.interval_minutes == 0 {
            return Err("dynamic_rates.luck_tide.interval_minutes must be > 0".into());
        }
        if self.dynamic_rates.luck_tide.candidate_maps.is_empty() {
            return Err("dynamic_rates.luck_tide.candidate_maps must not be empty".into());
        }
        if self.economy.death_immunity_pill.item_name.trim().is_empty()
            || self.economy.death_immunity_pill.price == 0
            || self.economy.death_immunity_pill.duration_seconds == 0
        {
            return Err("economy.death_immunity_pill must have name, price > 0, and duration_seconds > 0".into());
        }
        if self.pets_gacha.gacha.mythic_hard_pity == 0 || self.pets_gacha.gacha.rare_hard_pity == 0
        {
            return Err("pets_gacha hard pity thresholds must be > 0".into());
        }
        if self.pets_gacha.gacha.mythic_pool.is_empty() || self.pets_gacha.gacha.rare_pool.is_empty()
        {
            return Err("pets_gacha pools must not be empty".into());
        }
        for name in &self.pets_gacha.gacha.mythic_pool {
            if !self.pets_gacha.mythic_passives.contains_key(name) {
                return Err(format!(
                    "pets_gacha mythic pet '{name}' is missing an entry in mythic_passives"
                ));
            }
        }
        for spawn in &self.pets_gacha.extra_wild_pet_spawns {
            if spawn.pet_name.trim().is_empty()
                || spawn.map_name.trim().is_empty()
                || spawn.count == 0
            {
                return Err(format!(
                    "invalid extra_wild_pet_spawns entry for '{}' on '{}'",
                    spawn.pet_name, spawn.map_name
                ));
            }
        }
        if self.equipment_rules.affix_pool.is_empty() {
            return Err("equipment_rules.affix_pool must not be empty".into());
        }
        if self.equipment_rules.temporary_enchant.duration_seconds == 0 {
            return Err("equipment_rules.temporary_enchant.duration_seconds must be > 0".into());
        }
        self.economy_cycle.validate()?;
        self.titles.validate()?;
        Ok(())
    }

    pub fn policy_for_map(&self, map_name: &str) -> MapPolicyEntry {
        if let Some(found) = self
            .map_policy
            .maps
            .iter()
            .find(|entry| entry.map_name == map_name)
        {
            return found.clone();
        }
        let d = &self.map_policy.default_policy;
        MapPolicyEntry {
            map_name: map_name.to_string(),
            track: d.track,
            allow_afk: d.allow_afk,
            allow_death_immunity: d.allow_death_immunity,
            allow_gathering: d.allow_gathering,
            allow_wild_pet_capture: d.allow_wild_pet_capture,
            land_scroll_selectable: d.land_scroll_selectable,
            entrance: [640, 480],
            difficulty_tier: d.difficulty_tier,
            tier_label: d.tier_label.clone(),
            recommended_cp_min: d.recommended_cp_min,
            recommended_cp_optimal: d.recommended_cp_optimal,
            scale_monsters: d.scale_monsters,
            monster_target_level: d.monster_target_level,
            normal_monster_hp: d.normal_monster_hp,
            normal_monster_atk: d.normal_monster_atk,
            normal_monster_def: d.normal_monster_def,
            equip_drop_mult: d.equip_drop_mult,
            gold_affix_mult: d.gold_affix_mult,
            rare_drop_mult: d.rare_drop_mult,
            material_tier_label: d.material_tier_label.clone(),
        }
    }

    pub fn secret_realm_destination(&self, id_or_map: &str) -> Option<&SecretRealmDestination> {
        self.economy
            .secret_realm_scroll
            .destinations
            .iter()
            .find(|d| d.id == id_or_map || d.map_name == id_or_map)
    }

    pub fn utility_shop_item(&self, item_name: &str) -> Option<&UtilityShopItem> {
        self.economy
            .utility_shop
            .items
            .iter()
            .find(|i| i.name == item_name)
    }

    pub fn repair_cost_for_tier(&self, tier: EquipTier) -> u64 {
        let r = &self.economy.repair_costs_full_durability;
        match tier {
            EquipTier::Mortal => r.mortal,
            EquipTier::Spirit => r.spirit,
            EquipTier::Treasure => r.treasure,
            EquipTier::Immortal => r.immortal,
            EquipTier::Divine => r.divine,
        }
    }
}

// ---------------------------------------------------------------------------
// 1. economy.json
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EconomyConfig {
    pub schema_version: u32,
    pub currency: CurrencyConfig,
    pub starter_pack: StarterPackConfig,
    pub secret_realm_scroll: SecretRealmScrollConfig,
    pub utility_shop: UtilityShopConfig,
    pub death_immunity_pill: DeathImmunityPillConfig,
    pub repair_costs_full_durability: TierMoneyTable,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeathImmunityPillConfig {
    pub item_name: String,
    pub price: u64,
    pub duration_seconds: u64,
    pub allow_reuse_while_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurrencyConfig {
    pub display_name: String,
    pub max_balance: u64,
    pub allow_bound_currency: bool,
    pub stall_tax_bps: u32,
    pub direct_trade_tax_bps: u32,
    pub enable_cash_shop: bool,
    pub enable_offline_afk: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StarterPackConfig {
    pub money: u64,
    pub pet: StarterPetConfig,
    pub ascension_pills: Vec<String>,
    pub exp_pill_name: String,
    pub exp_pill_count: u16,
    pub permanent_scrolls: Vec<String>,
    pub grant_legacy_equipment: bool,
    pub grant_legacy_mount: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StarterPetConfig {
    pub name: String,
    pub level: u8,
    pub stars: u8,
    pub faith: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecretRealmScrollConfig {
    pub item_name: String,
    pub destinations: Vec<SecretRealmDestination>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecretRealmDestination {
    pub id: String,
    pub label: String,
    pub map_name: String,
    pub entry_fee: u64,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UtilityShopConfig {
    pub shop_name: String,
    pub free_vending_enabled: bool,
    pub delisted_items: Vec<String>,
    pub items: Vec<UtilityShopItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UtilityShopItem {
    pub name: String,
    pub price: u64,
    pub duration_seconds: Option<u64>,
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TierMoneyTable {
    pub mortal: u64,
    pub spirit: u64,
    pub treasure: u64,
    pub immortal: u64,
    pub divine: u64,
}

// ---------------------------------------------------------------------------
// 2. map_policy.json
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapTrack {
    City,
    EastChina,
    CentralChina,
    SecretRealm,
}

fn default_one_f64() -> f64 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnderpowerPressureConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_pressure_threshold")]
    pub threshold_ratio: f64,
    #[serde(default = "default_pressure_in_mult")]
    pub max_incoming_damage_mult: f64,
    #[serde(default = "default_pressure_out_mult")]
    pub min_outgoing_damage_mult: f64,
}

fn default_true() -> bool {
    true
}
fn default_pressure_threshold() -> f64 {
    0.75
}
fn default_pressure_in_mult() -> f64 {
    2.4
}
fn default_pressure_out_mult() -> f64 {
    0.25
}

impl Default for UnderpowerPressureConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            threshold_ratio: 0.75,
            max_incoming_damage_mult: 2.4,
            min_outgoing_damage_mult: 0.25,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapPolicyConfig {
    pub schema_version: u32,
    pub default_policy: MapPolicyDefault,
    #[serde(default)]
    pub underpower_pressure: UnderpowerPressureConfig,
    pub maps: Vec<MapPolicyEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapPolicyDefault {
    pub track: MapTrack,
    pub allow_afk: bool,
    pub allow_death_immunity: bool,
    pub allow_gathering: bool,
    pub allow_wild_pet_capture: bool,
    pub land_scroll_selectable: bool,
    #[serde(default)]
    pub difficulty_tier: u8,
    #[serde(default)]
    pub tier_label: String,
    #[serde(default)]
    pub recommended_cp_min: u64,
    #[serde(default)]
    pub recommended_cp_optimal: u64,
    #[serde(default)]
    pub scale_monsters: bool,
    #[serde(default)]
    pub monster_target_level: u8,
    #[serde(default)]
    pub normal_monster_hp: i32,
    #[serde(default)]
    pub normal_monster_atk: i32,
    #[serde(default)]
    pub normal_monster_def: i32,
    #[serde(default = "default_one_f64")]
    pub equip_drop_mult: f64,
    #[serde(default = "default_one_f64")]
    pub gold_affix_mult: f64,
    #[serde(default = "default_one_f64")]
    pub rare_drop_mult: f64,
    #[serde(default)]
    pub material_tier_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapPolicyEntry {
    pub map_name: String,
    pub track: MapTrack,
    pub allow_afk: bool,
    pub allow_death_immunity: bool,
    pub allow_gathering: bool,
    pub allow_wild_pet_capture: bool,
    pub land_scroll_selectable: bool,
    pub entrance: [i32; 2],
    #[serde(default)]
    pub difficulty_tier: u8,
    #[serde(default)]
    pub tier_label: String,
    #[serde(default)]
    pub recommended_cp_min: u64,
    #[serde(default)]
    pub recommended_cp_optimal: u64,
    #[serde(default)]
    pub scale_monsters: bool,
    #[serde(default)]
    pub monster_target_level: u8,
    #[serde(default)]
    pub normal_monster_hp: i32,
    #[serde(default)]
    pub normal_monster_atk: i32,
    #[serde(default)]
    pub normal_monster_def: i32,
    #[serde(default = "default_one_f64")]
    pub equip_drop_mult: f64,
    #[serde(default = "default_one_f64")]
    pub gold_affix_mult: f64,
    #[serde(default = "default_one_f64")]
    pub rare_drop_mult: f64,
    #[serde(default)]
    pub material_tier_label: String,
}

// ---------------------------------------------------------------------------
// 3. dynamic_rates.json
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DynamicRatesConfig {
    pub schema_version: u32,
    pub timezone_offset_hours: i32,
    pub caps: DynamicRateCaps,
    pub schedules: DynamicRateSchedules,
    pub luck_tide: LuckTideConfig,
    pub soft_pity: SoftPityConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DynamicRateCaps {
    pub max_equip_drop_rate: f64,
    pub max_gold_affix_rate: f64,
    pub max_rare_drop_multiplier: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DynamicRateSchedules {
    pub weekday: RatePeriodConfig,
    pub prime_time: PrimeTimeConfig,
    pub weekend: RatePeriodConfig,
    pub holiday: HolidayRateConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RatePeriodConfig {
    pub label: String,
    pub equip_drop_mult: f64,
    pub gold_affix_mult: f64,
    pub rare_drop_mult: f64,
    pub boss_respawn_mult: f64,
    pub bonus_beast_token_chance: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrimeTimeConfig {
    pub label: String,
    pub start_hour: u32,
    pub end_hour: u32,
    pub equip_drop_mult: f64,
    pub gold_affix_mult: f64,
    pub rare_drop_mult: f64,
    pub boss_respawn_mult: f64,
    pub bonus_beast_token_chance: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HolidayRateConfig {
    pub label: String,
    pub equip_drop_mult: f64,
    pub gold_affix_mult: f64,
    pub rare_drop_mult: f64,
    pub boss_respawn_mult: f64,
    pub bonus_beast_token_chance: f64,
    pub dates_mm_dd: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LuckTideConfig {
    pub interval_minutes: u64,
    pub active_map_count: usize,
    pub gold_affix_mult: f64,
    pub rare_drop_mult: f64,
    pub elite_respawn_speedup: f64,
    pub candidate_maps: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SoftPityConfig {
    pub manual_central_only: bool,
    pub step_bonus: f64,
    pub max_multiplier: f64,
    pub gold_equip_dry_threshold: u32,
    pub gold_equip_batch_size: u32,
    pub enhance_gem_dry_threshold: u32,
    pub enhance_gem_batch_size: u32,
    pub rare_consumable_dry_threshold: u32,
    pub rare_consumable_batch_size: u32,
}

// ---------------------------------------------------------------------------
// 4. equipment_rules.json
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EquipTier {
    Mortal = 0,
    Spirit = 1,
    Treasure = 2,
    Immortal = 3,
    Divine = 4,
}

impl EquipTier {
    pub fn from_item_class(item_class: u8) -> Self {
        match item_class {
            0 => Self::Mortal,
            1 => Self::Spirit,
            2 => Self::Treasure,
            3 => Self::Immortal,
            _ => Self::Divine,
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn next(self) -> Option<Self> {
        match self {
            Self::Mortal => Some(Self::Spirit),
            Self::Spirit => Some(Self::Treasure),
            Self::Treasure => Some(Self::Immortal),
            Self::Immortal => Some(Self::Divine),
            Self::Divine => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EquipmentRulesConfig {
    pub schema_version: u32,
    pub auto_identify_on_drop: bool,
    pub allow_permanent_refine: bool,
    pub allow_shard_direct_exchange: bool,
    pub monster_drop_tables: HashMap<String, MonsterDropTable>,
    pub central_rare_drops: CentralRareDropsConfig,
    pub tier_affix_rules: HashMap<EquipTier, TierAffixRule>,
    pub affix_pool: Vec<AffixDef>,
    pub recycle_yields: HashMap<EquipTier, RecycleYield>,
    pub tier_upgrades: Vec<TierUpgradeRecipe>,
    pub temporary_enchant: TemporaryEnchantConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonsterDropTable {
    pub drop_chance: f64,
    pub tier_weights: HashMap<EquipTier, u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CentralRareDropsConfig {
    pub enhance_gem_name: String,
    pub enhance_gem_rates: HashMap<String, f64>,
    pub rare_consumable_rates: HashMap<String, f64>,
    pub rare_consumable_pool: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TierAffixRule {
    pub count_weights: Vec<[u32; 2]>,
    pub base_gold_chance: f64,
    pub guaranteed_gold: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AffixDef {
    pub id: String,
    pub label: String,
    pub normal_range: [i32; 2],
    pub gold_range: [i32; 2],
    pub unit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecycleYield {
    pub money: u64,
    pub numen: u64,
    pub gem_shard_chance: f64,
    pub divine_shards: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TierUpgradeRecipe {
    pub from: EquipTier,
    pub to: EquipTier,
    pub material_name: String,
    pub material_count: u32,
    pub money_cost: u64,
    pub preserve_affixes: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemporaryEnchantConfig {
    pub duration_seconds: u64,
    pub allow_stack_duration: bool,
    pub pause_on_trade: bool,
    pub tier_costs: HashMap<EquipTier, EnchantTierCost>,
    pub directions: Vec<EnchantDirectionDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnchantTierCost {
    pub mob_material_count: u32,
    pub gather_material_count: u32,
    pub money_cost: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnchantDirectionDef {
    pub id: String,
    pub label: String,
    pub mob_material: String,
    pub gather_material: String,
    pub tier_values: [i32; 5],
    pub unit: String,
}

// ---------------------------------------------------------------------------
// 5. world_bosses.json
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldBossesConfig {
    pub schema_version: u32,
    pub ownership_mode: String,
    pub party_share: bool,
    pub chat_coord_click_mode: String,
    /// When true, all `rare_world_bosses` spawn together on one shared wave clock.
    #[serde(default)]
    pub simultaneous_rare_wave: bool,
    /// Shared respawn wave interval (minutes) when `simultaneous_rare_wave` is enabled.
    #[serde(default)]
    pub rare_wave_interval_minutes: u64,
    pub fixed_bosses: Vec<FixedBossDef>,
    pub rare_world_bosses: Vec<RareWorldBossDef>,
    pub mount_special_affixes: Vec<MountAffixDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FixedBossDef {
    pub id: String,
    pub name: String,
    pub map_name: String,
    pub spawn_points: Vec<[i32; 2]>,
    pub respawn_minutes: u64,
    pub guaranteed_divine_equip: u32,
    pub extra_immortal_equip: u32,
    pub enhance_gems: [u32; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RareWorldBossDef {
    pub id: String,
    pub name: String,
    pub map_name: String,
    pub spawn_points: Vec<[i32; 2]>,
    pub respawn_minutes: u64,
    pub mount_drop_chance: f64,
    pub mount_double_affix_chance: f64,
    pub mount_pool: Vec<String>,
    pub guaranteed_beast_tokens: [u32; 2],
    pub guaranteed_divine_shards: [u32; 2],
    pub guaranteed_enhance_gems: [u32; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MountAffixDef {
    pub id: String,
    pub label: String,
    pub min: i32,
    pub max: i32,
    pub unit: String,
}

// ---------------------------------------------------------------------------
// 6. pets_gacha.json
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PetsGachaConfig {
    pub schema_version: u32,
    pub allow_wild_basic_capture: bool,
    pub pet_bound_spring: PetBoundSpringConfig,
    pub gacha: GachaPoolConfig,
    pub mythic_passives: HashMap<String, MythicPetPassiveConfig>,
    #[serde(default)]
    pub extra_wild_pet_spawns: Vec<ExtraWildPetSpawnConfig>,
}

fn default_wild_pet_respawn_secs() -> u64 {
    30
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtraWildPetSpawnConfig {
    pub pet_name: String,
    pub map_name: String,
    pub level: u16,
    pub count: usize,
    #[serde(default = "default_wild_pet_respawn_secs")]
    pub respawn_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PetBoundSpringConfig {
    pub enabled: bool,
    pub transfer_on_trade: bool,
    pub dew_item_name: String,
    pub dew_duration_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GachaPoolConfig {
    pub token_item_name: String,
    pub token_tradable: bool,
    pub mythic_chance: f64,
    pub mythic_hard_pity: u32,
    pub rare_chance: f64,
    pub rare_hard_pity: u32,
    pub mythic_pool: Vec<String>,
    pub rare_pool: Vec<String>,
    pub growth_rewards: Vec<GachaGrowthReward>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GachaGrowthReward {
    pub item_name: String,
    pub count: u32,
    pub weight: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MythicPetPassiveConfig {
    #[serde(default)]
    pub boss_damage_pct: i32,
    #[serde(default)]
    pub guaranteed_crit_every_n_hits: u32,
    #[serde(default)]
    pub cleave_proc_chance: f64,
    #[serde(default)]
    pub cleave_damage_pct: i32,
    #[serde(default)]
    pub lifesteal_pct: i32,
    #[serde(default)]
    pub cheat_death_invuln_secs: u64,
    #[serde(default)]
    pub cheat_death_heal_pct: i32,
    #[serde(default)]
    pub cheat_death_cd_secs: u64,
    #[serde(default)]
    pub damage_reduce_pct: i32,
    #[serde(default)]
    pub wuxing_atk_pct: i32,
    #[serde(default)]
    pub cooldown_reduce_pct: i32,
    #[serde(default)]
    pub mp_regen_pct_per_sec: i32,
    #[serde(default)]
    pub kill_money_bonus_pct: i32,
    #[serde(default)]
    pub recycle_money_bonus_pct: i32,
    #[serde(default)]
    pub equip_drop_bonus_pct: i32,
    #[serde(default)]
    pub all_stats_pct: i32,
    #[serde(default)]
    pub move_speed_pct: i32,
    #[serde(default)]
    pub pity_step_speedup_pct: i32,
}

// ---------------------------------------------------------------------------
// 7. dungeons_dailies.json
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DungeonsDailiesConfig {
    pub schema_version: u32,
    pub sky_tower: SkyTowerV3Config,
    pub beast_valley: BeastValleyV3Config,
    pub wind_platform: WindPlatformV3Config,
    pub dailies: Vec<QuestV3Def>,
    pub weeklies: Vec<QuestV3Def>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkyTowerV3Config {
    pub max_floors: u32,
    pub floor_clear_money_base: u64,
    pub floor_clear_money_per_floor: u64,
    pub milestone_floors: Vec<TowerMilestoneReward>,
    pub weekly_ranking: WeeklyRankingConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TowerMilestoneReward {
    pub floor: u32,
    pub upgrade_gems: u32,
    pub enhance_gems: u32,
    pub divine_shards: u32,
    pub beast_tokens: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeeklyRankingConfig {
    pub settle_weekday: String,
    pub settle_hour: u32,
    pub tiers: Vec<WeeklyRankingTier>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeeklyRankingTier {
    pub min_rank: u32,
    pub max_rank: u32,
    pub beast_tokens: u32,
    pub divine_shards: u32,
    pub enhance_gems: u32,
    pub money: u64,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeastValleyV3Config {
    pub daily_entries: u32,
    pub rewards: BeastValleyRewards,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeastValleyRewards {
    pub pet_spring_dew: u32,
    pub beast_soul_stones: u32,
    pub pet_exp_pills: u32,
    pub money: u64,
    pub s_rank_beast_token_chance: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindPlatformV3Config {
    pub daily_entries: u32,
    pub rewards: WindPlatformRewards,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindPlatformRewards {
    pub mount_feathers: u32,
    pub mount_upgrade_gems: u32,
    pub money: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestV3Def {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub submit_item: Option<String>,
    #[serde(default)]
    pub submit_count: u32,
    #[serde(default)]
    pub kill_central_elites: u32,
    #[serde(default)]
    pub complete_dungeons: u32,
    #[serde(default)]
    pub kill_world_bosses: u32,
    pub reward_money: u64,
    pub reward_upgrade_gems: u32,
    pub reward_beast_tokens: u32,
    pub reward_enhance_gems: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn repo_v3_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3")
    }

    #[test]
    fn loads_and_validates_all_repo_v3_configs() {
        let cfg = V3ConfigBundle::load_from_dir(&repo_v3_dir())
            .expect("data/v3/*.json must load and validate");
        assert_eq!(cfg.economy.currency.display_name, "钱");
        assert!(!cfg.economy.currency.allow_bound_currency);
        assert!(cfg.economy.currency.enable_cash_shop);
        assert!(!cfg.economy.currency.enable_offline_afk);
        assert!(cfg.economy_cycle.material_repair.money_cost_enabled);
        assert_eq!(cfg.economy.repair_costs_full_durability.divine, 150_000);
        assert!(cfg.economy.starter_pack.grant_legacy_equipment);
        assert!(cfg.economy.starter_pack.grant_legacy_mount);
        assert_eq!(cfg.economy_cycle.daily_core_caps.enhance_gem_field_cap, 8);
        assert_eq!(cfg.economy.starter_pack.money, 100_000);
        assert_eq!(cfg.economy.currency.stall_tax_bps, 0);

        // Central China forbids AFK and death immunity.
        let wudang = cfg.policy_for_map("武当山");
        assert_eq!(wudang.track, MapTrack::CentralChina);
        assert!(!wudang.allow_afk);
        assert!(!wudang.allow_death_immunity);

        // East China allows AFK and gathering.
        let xianxia = cfg.policy_for_map("仙霞岭");
        assert_eq!(xianxia.track, MapTrack::EastChina);
        assert!(xianxia.allow_afk);
        assert!(xianxia.allow_gathering);

        // Secret realm scroll charges money.
        let qixing = cfg.secret_realm_destination("七星洞二层").unwrap();
        assert_eq!(qixing.entry_fee, 20_000);

        // Expensive timed death-immunity pill replaces retired 免死金牌.
        assert!(cfg.utility_shop_item("免死金牌").is_none());
        assert!(cfg
            .economy
            .utility_shop
            .delisted_items
            .iter()
            .any(|d| d == "免死金牌"));
        let pill = cfg.utility_shop_item("免死丹").unwrap();
        assert_eq!(pill.price, 5_000_000);
        assert_eq!(pill.duration_seconds, None);
        assert_eq!(cfg.economy.death_immunity_pill.item_name, "免死丹");
        assert_eq!(cfg.economy.death_immunity_pill.price, 5_000_000);
        assert_eq!(cfg.economy.death_immunity_pill.duration_seconds, 86_400);
        assert!(!cfg.economy.death_immunity_pill.allow_reuse_while_active);

        // Title collection system (cosmetic & passive stats separated, zero paid renewal).
        assert!(!cfg.titles.allow_paid_renewal);
        assert!(cfg.titles.titles.len() >= 20);
        assert_eq!(cfg.titles.milestones.len(), 5);
        assert!((cfg.titles.caps.max_attack_pct - 12.0).abs() < f64::EPSILON);
        assert_eq!(cfg.titles.caps.max_flat_hp, 1500);
        assert!(cfg.titles.find("tower_weekly_rank1").unwrap().is_timed());
        assert!(!cfg.titles.find("starter_welcome").unwrap().is_timed());
    }
}
