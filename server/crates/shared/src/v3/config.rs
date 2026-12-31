//! Strongly-typed schemas and loader/validator for `data/v3/*.json`.
//!
//! All XLQY 3.0 gameplay rules live in these external JSON configs so balance,
//! holidays, prices, map policies, Boss drops, and gacha pools can be tuned
//! without recompiling Rust or GDScript (reloaded on server restart).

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
    pub team: TeamConfig,
}

impl V3ConfigBundle {
    /// Load the compiled XLQY 3.0 rules zero-JSON from `world_tables.fbs`.
    /// Accepts either the root `data/` directory or its `data/v3/` child.
    pub fn load_from_dir(dir: &Path) -> Result<Self, String> {
        let direct = dir.join("world_tables.fbs");
        let fbs_path = if direct.is_file() {
            direct
        } else if let Some(parent) = dir.parent().filter(|p| p.join("world_tables.fbs").is_file()) {
            parent.join("world_tables.fbs")
        } else {
            return Err(format!(
                "world_tables.fbs not found in {} or its parent",
                dir.display()
            ));
        };
        Self::load_from_world_tables_file(&fbs_path)
    }

    /// Read and decode `V3ConfigBundle` zero-JSON from a `world_tables.fbs` file.
    pub fn load_from_world_tables_file(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path)
            .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        Self::from_world_tables_bytes(&bytes)
    }

    /// Decode `V3ConfigBundle` zero-JSON from verified `world_tables.fbs` bytes.
    pub fn from_world_tables_bytes(bytes: &[u8]) -> Result<Self, String> {
        let root = crate::world_tables_fb::verify_world_tables(bytes)?;
        Self::from_world_tables(&root)
    }

    /// Decode `V3ConfigBundle` zero-JSON from an already-verified `WorldTables` root.
    pub fn from_world_tables(root: &crate::world_tables_fb::WorldTables<'_>) -> Result<Self, String> {
        super::world_tables_decode::decode_v3_bundle(root)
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
        if !(0.0..=3.0).contains(&self.dynamic_rates.luck_tide.elite_respawn_speedup) {
            return Err("dynamic_rates.luck_tide.elite_respawn_speedup must be 0 to 3".into());
        }
        if self.dynamic_rates.luck_tide.candidate_maps.is_empty() {
            return Err("dynamic_rates.luck_tide.candidate_maps must not be empty".into());
        }
        let soul = &self.economy.soul_drop;
        if soul.item_name.trim().is_empty() || soul.one_in == 0 {
            return Err("economy.soul_drop must have an item_name and one_in > 0".into());
        }
        let events = &self.economy.event_rewards;
        if events.beast_chase_daily < 1
            || events.weeding_daily < 1
            || events.wedding_invitations_daily < 1
        {
            return Err("economy.event_rewards must all be > 0".into());
        }
        if self.economy.death_immunity_pill.item_name.trim().is_empty()
            || self.economy.death_immunity_pill.price == 0
            || self.economy.death_immunity_pill.duration_seconds == 0
        {
            return Err(
                "economy.death_immunity_pill must have name, price > 0, and duration_seconds > 0"
                    .into(),
            );
        }
        let team = &self.team;
        if [
            team.leader_away_secs,
            team.leader_away_restart_secs,
            team.empty_team_days,
        ]
        .contains(&0)
        {
            return Err("team: every time must be > 0".into());
        }
        let enchant = &self.equipment_rules.temporary_enchant;
        if !(0.0..=1.0).contains(&enchant.mob_material_chance) || enchant.directions.is_empty() {
            return Err("temporary_enchant needs directions and a chance in 0..=1".into());
        }
        let affixes = self
            .equipment_rules
            .affix_pool
            .iter()
            .map(|affix| &affix.id);
        let on_mounts = self
            .world_bosses
            .mount_special_affixes
            .iter()
            .map(|affix| &affix.id);
        let effects = enchant
            .directions
            .iter()
            .flat_map(|direction| &direction.effects);
        for id in affixes
            .chain(on_mounts)
            .chain(effects.map(|effect| &effect.id))
        {
            if !super::perks::Perks::default().add(id, 0.0) {
                return Err(format!("no effect is known for the attribute {id}"));
            }
        }
        if self.pets_gacha.gacha.mythic_hard_pity == 0 || self.pets_gacha.gacha.rare_hard_pity == 0
        {
            return Err("pets_gacha hard pity thresholds must be > 0".into());
        }
        if self.pets_gacha.gacha.mythic_pool.is_empty()
            || self.pets_gacha.gacha.rare_pool.is_empty()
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
        self.map_policy.validate_drop_level_groups()?;
        self.world_bosses.validate_mount_bosses()?;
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
            no_numen_from_level: d.no_numen_from_level,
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
    pub soul_exchange: SoulExchangeConfig,
    pub soul_drop: SoulDropConfig,
    pub event_rewards: EventRewardsConfig,
    /// Items nobody may trade, wherever they come from.
    pub always_bound_items: Vec<String>,
    pub repair_costs_full_durability: TierMoneyTable,
}

/// The first 魔魄 a character hands in each day pay this experience.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SoulExchangeConfig {
    pub daily_count: i32,
    pub exp: i64,
}

/// How often a day a character is paid by an event or an exchange.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct EventRewardsConfig {
    /// 驱赶年兽: beasts that leave a 春节小礼包.
    pub beast_chase_daily: i32,
    /// 锄草: fields weeded with the 寻宝锄.
    pub weeding_daily: i32,
    /// 杭州城守将: exchanges of ten 幽冥令.
    pub token_exchange_daily: i32,
    /// 杭州城怪人: monsters that pay their killer.
    pub stranger_daily: i32,
    /// 赶走放火人: 天眼灵符 that call a soldier out, and soldiers that pay.
    pub arsonist_daily: i32,
    /// 农田保卫战: 五行显形符 that call a monster out, and monsters that pay.
    pub farmland_daily: i32,
    /// 府衙执事: the task 惩恶缉毒.
    pub drug_task_daily: i32,
    /// 红娘: wedding invitations to everybody online.
    pub wedding_invitations_daily: i32,
}

/// Every monster of an ordinary map may leave a 魔魄. The treasure caves have
/// their own, much better, source scripts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SoulDropConfig {
    pub item_name: String,
    /// One kill in so many.
    pub one_in: u32,
    pub tracks: Vec<MapTrack>,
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

/// What a monster of a scaled map brings beside its attack. Accuracy is added
/// to the attack, and no armour stops an element attack: both keep the value
/// of the original monster unless that is more than so many per cent of the
/// attack its map gives it.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MonsterOffenceConfig {
    pub max_accuracy_pct: u32,
    pub max_element_attack_pct: u32,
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
    pub monster_offence: MonsterOffenceConfig,
    pub drop_level_groups: Vec<super::drop_levels::DropLevelGroup>,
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
    /// Characters from this level on earn no 元神 by killing here.
    #[serde(default)]
    pub no_numen_from_level: Option<u8>,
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
    /// Characters from this level on earn no 元神 by killing here.
    #[serde(default)]
    pub no_numen_from_level: Option<u8>,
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
    pub allow_permanent_refine: bool,
    pub allow_shard_direct_exchange: bool,
    pub monster_drop_tables: HashMap<String, MonsterDropTable>,
    pub central_rare_drops: CentralRareDropsConfig,
    pub tier_affix_rules: HashMap<EquipTier, TierAffixRule>,
    pub affix_pool: Vec<AffixDef>,
    pub recycle_yields: HashMap<EquipTier, RecycleYield>,
    pub perk_caps: PerkCaps,
    pub temporary_enchant: TemporaryEnchantConfig,
}

/// The most that all worn attributes and enchantments give together.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerkCaps {
    pub crit_rate: f64,
    pub lifesteal: f64,
    pub damage_reduce: f64,
    pub hp_regen: f64,
    /// Running speed goes in whole steps: one more for each of these
    /// percentages that titles, equipment and mount reach together.
    pub move_speed_steps_pct: Vec<f64>,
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemporaryEnchantConfig {
    pub duration_seconds: u64,
    pub pause_on_trade: bool,
    /// Chance that a kill in 华东 leaves the monster material of one of the
    /// directions; all are equally likely.
    pub mob_material_chance: f64,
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
    pub effects: Vec<EnchantEffect>,
}

/// One attribute of an enchantment, as a share of its value.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnchantEffect {
    pub id: String,
    pub share: f64,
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
    /// Life of a boss, in lives of an ordinary monster of its map.
    pub fixed_boss_life: i32,
    pub rare_boss_life: i32,
    /// How good the mount of a rare boss is.
    pub rare_mount_tier: EquipTier,
    pub fixed_bosses: Vec<FixedBossDef>,
    pub rare_world_bosses: Vec<RareWorldBossDef>,
    #[serde(default)]
    pub mount_bosses: Vec<MountBossDef>,
    pub mount_special_affixes: Vec<MountAffixDef>,
}

/// Where a boss of any kind appears.
#[derive(Debug, Clone, Copy)]
pub struct BossPlaces<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub map_name: &'a str,
    pub spawn_points: &'a [[i32; 2]],
}

impl WorldBossesConfig {
    /// Every boss: the fixed ones, the rare ones, the mount bosses.
    pub fn places(&self) -> impl Iterator<Item = BossPlaces<'_>> {
        let fixed = self.fixed_bosses.iter().map(|boss| BossPlaces {
            id: &boss.id,
            name: &boss.name,
            map_name: &boss.map_name,
            spawn_points: &boss.spawn_points,
        });
        let rare = self.rare_world_bosses.iter().map(|boss| BossPlaces {
            id: &boss.id,
            name: &boss.name,
            map_name: &boss.map_name,
            spawn_points: &boss.spawn_points,
        });
        let mount = self.mount_bosses.iter().map(|boss| BossPlaces {
            id: &boss.id,
            name: &boss.name,
            map_name: &boss.map_name,
            spawn_points: &boss.spawn_points,
        });
        fixed.chain(rare).chain(mount)
    }

    fn validate_mount_bosses(&self) -> Result<(), String> {
        for boss in &self.mount_bosses {
            let wrong = |what: &str| Err(format!("mount boss {}: {what}", boss.id));
            if boss.spawn_points.is_empty() || boss.life < 1 {
                return wrong("needs spawn_points and life > 0");
            }
            if boss.respawn_minutes == 0 || DAY_MINUTES % boss.respawn_minutes != 0 {
                return wrong("respawn_minutes must divide a day");
            }
            if boss.first_minute >= boss.respawn_minutes {
                return wrong("first_minute must be less than respawn_minutes");
            }
            if boss.mount_levels.is_empty() {
                return wrong("needs mount_levels");
            }
            if boss.mount_tiers.iter().all(|chance| chance.weight == 0) {
                return wrong("mount_tiers needs a weight > 0");
            }
            if !(0.0..=1.0).contains(&boss.mount_double_affix_chance) {
                return wrong("mount_double_affix_chance must be 0 to 1");
            }
            if boss.feathers[0] > boss.feathers[1] {
                return wrong("feathers must be [least, most]");
            }
        }
        Ok(())
    }
}

const DAY_MINUTES: u64 = 24 * 60;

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
    pub guaranteed_enhance_gems: [u32; 2],
}

/// A boss that exists for its mount: every kill gives exactly one.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MountBossDef {
    pub id: String,
    pub name: String,
    pub map_name: String,
    /// The ordinary monster of the map whose figure it has.
    pub looks_like: String,
    pub spawn_points: Vec<[i32; 2]>,
    /// It appears by the clock: `first_minute` after midnight (time zone of
    /// the dynamic rates) and then every `respawn_minutes`.
    pub respawn_minutes: u64,
    pub first_minute: u64,
    /// In lives of an ordinary monster of its map.
    pub life: i32,
    /// The winner gets the best of these that he can use.
    pub mount_levels: Vec<u8>,
    pub mount_tiers: Vec<MountTierChance>,
    /// How often the mount has two special attributes instead of one.
    pub mount_double_affix_chance: f64,
    /// 坐骑灵羽, at least and at most.
    pub feathers: [u32; 2],
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MountTierChance {
    pub tier: EquipTier,
    pub weight: u32,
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
    pub gacha: GachaPoolConfig,
    /// Where a pet's 溅射 strikes around the monster that was hit.
    pub cleave_area: CleaveArea,
    pub mythic_passives: HashMap<String, MythicPetPassiveConfig>,
    #[serde(default)]
    pub extra_wild_pet_spawns: Vec<ExtraWildPetSpawnConfig>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CleaveArea {
    /// Sideways; cells are twice as wide as high, so half of it up and down.
    pub radius_px: u16,
    pub max_targets: usize,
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
    pub enhance_gems: u32,
    pub money: u64,
    /// The id of the 7-day title in the titles table.
    pub title_id: Option<String>,
}

// ---------------------------------------------------------------------------
// 8. team.json
// ---------------------------------------------------------------------------

/// Members who are offline stay in their team; this is what still has an end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamConfig {
    pub schema_version: u32,
    /// How long a leader may be offline before somebody else leads.
    pub leader_away_secs: u64,
    /// The same after a restart of the server, when everybody has to come
    /// back and may have to update the client first.
    pub leader_away_restart_secs: u64,
    /// A team in which nobody was online for so long is no more.
    pub empty_team_days: u64,
}

impl Default for TeamConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            leader_away_secs: 60,
            leader_away_restart_secs: 180,
            empty_team_days: 7,
        }
    }
}

#[cfg(test)]
impl TeamConfig {
    /// A folder without the file has the defaults, so that it cannot keep the
    /// server from starting. A file with a mistake in it can.
    fn load(dir: &Path) -> Result<Self, String> {
        let path = dir.join("team.json");
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| format!("invalid team.json: {e}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("failed to read {}: {e}", path.display())),
        }
    }
}

#[cfg(test)]
impl V3ConfigBundle {
    fn load_from_json_dir(dir: &Path) -> Result<Self, String> {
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
            team: TeamConfig::load(dir)?,
        };
        bundle.validate()?;
        Ok(bundle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn repo_v3_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3")
    }

    #[test]
    fn a_mount_boss_that_cannot_work_is_refused() {
        let wrong: [fn(&mut MountBossDef); 7] = [
            |boss| boss.spawn_points.clear(),
            |boss| boss.life = 0,
            |boss| boss.respawn_minutes = 500,
            |boss| boss.first_minute = boss.respawn_minutes,
            |boss| boss.mount_levels.clear(),
            |boss| boss.mount_tiers.iter_mut().for_each(|chance| chance.weight = 0),
            |boss| boss.feathers = [4, 2],
        ];
        for (case, spoil) in wrong.iter().enumerate() {
            // Arrange
            let mut bosses = V3ConfigBundle::load_from_dir(&repo_v3_dir()).unwrap().world_bosses;
            let good = bosses.validate_mount_bosses();
            spoil(&mut bosses.mount_bosses[1]);

            // Act
            let refusal = bosses.validate_mount_bosses();

            // Assert
            assert_eq!(good, Ok(()));
            assert!(refusal.unwrap_err().contains("mount_boss_wuxing"), "case {case}");
        }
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

    /// A copy of the rules with `team` in the file for the teams.
    fn rules_with_team_file(team: Option<&str>) -> Result<V3ConfigBundle, String> {
        static COPIES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let copy = COPIES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("xlqy-rules-{}-{copy}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for file in std::fs::read_dir(repo_v3_dir()).unwrap() {
            let file = file.unwrap();
            if file.file_type().unwrap().is_file() && file.file_name() != "team.json" {
                std::fs::copy(file.path(), dir.join(file.file_name())).unwrap();
            }
        }
        if let Some(team) = team {
            std::fs::write(dir.join("team.json"), team).unwrap();
        }
        let rules = V3ConfigBundle::load_from_json_dir(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        rules
    }

    #[test]
    fn without_a_team_file_the_teams_have_the_same_rules() {
        // Arrange
        let with_the_file = V3ConfigBundle::load_from_dir(&repo_v3_dir()).unwrap().team;

        // Act
        let without = rules_with_team_file(None)
            .expect("the file may be missing")
            .team;

        // Assert
        assert_eq!(without, with_the_file);
    }

    #[test]
    fn a_team_file_with_a_mistake_is_refused() {
        // Arrange
        let mistake = r#"{"schema_version": 1, "leader_away_secs": 60}"#;

        // Act
        let rules = rules_with_team_file(Some(mistake));

        // Assert
        let error = rules.err().expect("a refusal");
        assert!(error.starts_with("invalid team.json"), "{error}");
    }

    #[test]
    fn world_tables_fbs_matches_json_v3_bundle_field_for_field() {
        let fbs = V3ConfigBundle::load_from_dir(&repo_v3_dir()).expect("load world_tables.fbs");
        let json = V3ConfigBundle::load_from_json_dir(&repo_v3_dir()).expect("load data/v3 json");

        assert_eq!(
            serde_json::to_value(&fbs.economy).unwrap(),
            serde_json::to_value(&json.economy).unwrap()
        );
        assert_eq!(
            serde_json::to_value(&fbs.economy_cycle).unwrap(),
            serde_json::to_value(&json.economy_cycle).unwrap()
        );
        assert_eq!(
            serde_json::to_value(&fbs.map_policy).unwrap(),
            serde_json::to_value(&json.map_policy).unwrap()
        );
        assert_eq!(
            serde_json::to_value(&fbs.dynamic_rates).unwrap(),
            serde_json::to_value(&json.dynamic_rates).unwrap()
        );
        assert_eq!(
            serde_json::to_value(&fbs.equipment_rules).unwrap(),
            serde_json::to_value(&json.equipment_rules).unwrap()
        );
        assert_eq!(
            serde_json::to_value(&fbs.world_bosses).unwrap(),
            serde_json::to_value(&json.world_bosses).unwrap()
        );
        assert_eq!(
            serde_json::to_value(&fbs.pets_gacha).unwrap(),
            serde_json::to_value(&json.pets_gacha).unwrap()
        );
        assert_eq!(
            serde_json::to_value(&fbs.dungeons_dailies).unwrap(),
            serde_json::to_value(&json.dungeons_dailies).unwrap()
        );
        assert_eq!(
            serde_json::to_value(&fbs.titles).unwrap(),
            serde_json::to_value(&json.titles).unwrap()
        );
        assert_eq!(fbs.team, json.team);
    }
}
