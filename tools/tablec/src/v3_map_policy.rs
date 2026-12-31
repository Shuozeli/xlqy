//! Compilers for `v3/map_policy.json`, `v3/dynamic_rates.json`, `v3/world_bosses.json`.

use crate::common::{str_vec, InputLoader};
use crate::enums::parse_map_track;
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::Result;
use serde::Deserialize;

fn default_one() -> f64 {
    1.0
}
fn default_true() -> bool {
    true
}
fn default_threshold() -> f64 {
    0.75
}
fn default_in_mult() -> f64 {
    2.4
}
fn default_out_mult() -> f64 {
    0.25
}

#[derive(Debug, Deserialize)]
struct UnderpowerJson {
    #[serde(default = "default_true")]
    enabled: bool,
    #[serde(default = "default_threshold")]
    threshold_ratio: f64,
    #[serde(default = "default_in_mult")]
    max_incoming_damage_mult: f64,
    #[serde(default = "default_out_mult")]
    min_outgoing_damage_mult: f64,
}

impl Default for UnderpowerJson {
    fn default() -> Self {
        Self {
            enabled: true,
            threshold_ratio: 0.75,
            max_incoming_damage_mult: 2.4,
            min_outgoing_damage_mult: 0.25,
        }
    }
}

#[derive(Debug, Deserialize)]
struct OffenceJson {
    max_accuracy_pct: u32,
    max_element_attack_pct: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DropLevelGroupJson {
    id: String,
    highest_level: Option<u16>,
    maps: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct MapPolicyEntryJson {
    #[serde(default)]
    map_name: String,
    track: String,
    allow_afk: bool,
    allow_death_immunity: bool,
    allow_gathering: bool,
    allow_wild_pet_capture: bool,
    land_scroll_selectable: bool,
    #[serde(default = "default_entrance")]
    entrance: [i32; 2],
    #[serde(default)]
    difficulty_tier: u8,
    #[serde(default)]
    tier_label: String,
    #[serde(default)]
    recommended_cp_min: u64,
    #[serde(default)]
    recommended_cp_optimal: u64,
    #[serde(default)]
    scale_monsters: bool,
    #[serde(default)]
    monster_target_level: u8,
    #[serde(default)]
    normal_monster_hp: i32,
    #[serde(default)]
    normal_monster_atk: i32,
    #[serde(default)]
    normal_monster_def: i32,
    #[serde(default)]
    no_numen_from_level: Option<u8>,
    #[serde(default = "default_one")]
    equip_drop_mult: f64,
    #[serde(default = "default_one")]
    gold_affix_mult: f64,
    #[serde(default = "default_one")]
    rare_drop_mult: f64,
    #[serde(default)]
    material_tier_label: String,
}

fn default_entrance() -> [i32; 2] {
    [640, 480]
}

#[derive(Debug, Deserialize)]
struct MapPolicyFileJson {
    schema_version: u32,
    default_policy: MapPolicyEntryJson,
    #[serde(default)]
    underpower_pressure: UnderpowerJson,
    monster_offence: OffenceJson,
    drop_level_groups: Vec<DropLevelGroupJson>,
    maps: Vec<MapPolicyEntryJson>,
}

fn build_policy_entry<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    e: &MapPolicyEntryJson,
) -> Result<flatbuffers::WIPOffset<fb::MapPolicyEntryTable<'a>>> {
    let map_name = Some(b.create_string(&e.map_name));
    let tier_label = Some(b.create_string(&e.tier_label));
    let material_tier_label = Some(b.create_string(&e.material_tier_label));
    let ent = fb::PointI32::new(e.entrance[0], e.entrance[1]);
    Ok(fb::MapPolicyEntryTable::create(
        b,
        &fb::MapPolicyEntryTableArgs {
            map_name,
            track: parse_map_track(&e.track)?,
            allow_afk: e.allow_afk,
            allow_death_immunity: e.allow_death_immunity,
            allow_gathering: e.allow_gathering,
            allow_wild_pet_capture: e.allow_wild_pet_capture,
            land_scroll_selectable: e.land_scroll_selectable,
            entrance: Some(&ent),
            difficulty_tier: e.difficulty_tier,
            tier_label,
            recommended_cp_min: e.recommended_cp_min,
            recommended_cp_optimal: e.recommended_cp_optimal,
            scale_monsters: e.scale_monsters,
            monster_target_level: e.monster_target_level,
            normal_monster_hp: e.normal_monster_hp,
            normal_monster_atk: e.normal_monster_atk,
            normal_monster_def: e.normal_monster_def,
            no_numen_from_level: e.no_numen_from_level.unwrap_or(0),
            has_no_numen_from_level: e.no_numen_from_level.is_some(),
            equip_drop_mult: e.equip_drop_mult,
            gold_affix_mult: e.gold_affix_mult,
            rare_drop_mult: e.rare_drop_mult,
            material_tier_label,
        },
    ))
}

pub fn compile_v3_map_policy<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::V3MapPolicyTable<'a>>> {
    let src: MapPolicyFileJson = loader.read_json("v3/map_policy.json")?;
    let default_policy = Some(build_policy_entry(b, &src.default_policy)?);
    let grp_offs: Vec<_> = src
        .drop_level_groups
        .iter()
        .map(|g| {
            let id = Some(b.create_string(&g.id));
            let maps = Some(str_vec(b, &g.maps));
            fb::DropLevelGroupTable::create(
                b,
                &fb::DropLevelGroupTableArgs {
                    id,
                    highest_level: g.highest_level.unwrap_or(0),
                    has_highest_level: g.highest_level.is_some(),
                    maps,
                },
            )
        })
        .collect();
    let mut map_offs = Vec::with_capacity(src.maps.len());
    for m in &src.maps {
        map_offs.push(build_policy_entry(b, m)?);
    }
    let drop_level_groups = Some(b.create_vector(&grp_offs));
    let maps = Some(b.create_vector(&map_offs));
    Ok(fb::V3MapPolicyTable::create(
        b,
        &fb::V3MapPolicyTableArgs {
            schema_version: src.schema_version,
            default_policy,
            pressure_enabled: src.underpower_pressure.enabled,
            pressure_threshold_ratio: src.underpower_pressure.threshold_ratio,
            pressure_max_incoming_mult: src.underpower_pressure.max_incoming_damage_mult,
            pressure_min_outgoing_mult: src.underpower_pressure.min_outgoing_damage_mult,
            offence_max_accuracy_pct: src.monster_offence.max_accuracy_pct,
            offence_max_element_attack_pct: src.monster_offence.max_element_attack_pct,
            drop_level_groups,
            maps,
        },
    ))
}

#[derive(Debug, Deserialize)]
struct RatePeriodJson {
    label: String,
    equip_drop_mult: f64,
    gold_affix_mult: f64,
    rare_drop_mult: f64,
    boss_respawn_mult: f64,
    bonus_beast_token_chance: f64,
}

#[derive(Debug, Deserialize)]
struct PrimeTimeJson {
    #[serde(flatten)]
    period: RatePeriodJson,
    start_hour: u32,
    end_hour: u32,
}

#[derive(Debug, Deserialize)]
struct HolidayRateJson {
    #[serde(flatten)]
    period: RatePeriodJson,
    dates_mm_dd: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct SchedulesJson {
    weekday: RatePeriodJson,
    prime_time: PrimeTimeJson,
    weekend: RatePeriodJson,
    holiday: HolidayRateJson,
}

#[derive(Debug, Deserialize)]
struct RateCapsJson {
    max_equip_drop_rate: f64,
    max_gold_affix_rate: f64,
    max_rare_drop_multiplier: f64,
}

#[derive(Debug, Deserialize)]
struct LuckTideJson {
    interval_minutes: u64,
    active_map_count: u32,
    gold_affix_mult: f64,
    rare_drop_mult: f64,
    elite_respawn_speedup: f64,
    candidate_maps: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct SoftPityJson {
    manual_central_only: bool,
    step_bonus: f64,
    max_multiplier: f64,
    gold_equip_dry_threshold: u32,
    gold_equip_batch_size: u32,
    enhance_gem_dry_threshold: u32,
    enhance_gem_batch_size: u32,
    rare_consumable_dry_threshold: u32,
    rare_consumable_batch_size: u32,
}

#[derive(Debug, Deserialize)]
struct DynamicRatesJson {
    schema_version: u32,
    timezone_offset_hours: i32,
    caps: RateCapsJson,
    schedules: SchedulesJson,
    luck_tide: LuckTideJson,
    soft_pity: SoftPityJson,
}

fn build_period<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    p: &RatePeriodJson,
) -> flatbuffers::WIPOffset<fb::RatePeriodTable<'a>> {
    let label = Some(b.create_string(&p.label));
    fb::RatePeriodTable::create(
        b,
        &fb::RatePeriodTableArgs {
            label,
            equip_drop_mult: p.equip_drop_mult,
            gold_affix_mult: p.gold_affix_mult,
            rare_drop_mult: p.rare_drop_mult,
            boss_respawn_mult: p.boss_respawn_mult,
            bonus_beast_token_chance: p.bonus_beast_token_chance,
        },
    )
}

pub fn compile_v3_dynamic_rates<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::V3DynamicRatesTable<'a>>> {
    let src: DynamicRatesJson = loader.read_json("v3/dynamic_rates.json")?;
    let weekday = Some(build_period(b, &src.schedules.weekday));
    let prime_time = Some(build_period(b, &src.schedules.prime_time.period));
    let weekend = Some(build_period(b, &src.schedules.weekend));
    let holiday = Some(build_period(b, &src.schedules.holiday.period));
    let holiday_dates_mm_dd = Some(str_vec(b, &src.schedules.holiday.dates_mm_dd));
    let luck_tide_candidate_maps = Some(str_vec(b, &src.luck_tide.candidate_maps));
    Ok(fb::V3DynamicRatesTable::create(
        b,
        &fb::V3DynamicRatesTableArgs {
            schema_version: src.schema_version,
            timezone_offset_hours: src.timezone_offset_hours,
            cap_max_equip_drop_rate: src.caps.max_equip_drop_rate,
            cap_max_gold_affix_rate: src.caps.max_gold_affix_rate,
            cap_max_rare_drop_multiplier: src.caps.max_rare_drop_multiplier,
            weekday,
            prime_time,
            prime_start_hour: src.schedules.prime_time.start_hour,
            prime_end_hour: src.schedules.prime_time.end_hour,
            weekend,
            holiday,
            holiday_dates_mm_dd,
            luck_tide_interval_minutes: src.luck_tide.interval_minutes,
            luck_tide_active_map_count: src.luck_tide.active_map_count,
            luck_tide_gold_affix_mult: src.luck_tide.gold_affix_mult,
            luck_tide_rare_drop_mult: src.luck_tide.rare_drop_mult,
            luck_tide_elite_respawn_speedup: src.luck_tide.elite_respawn_speedup,
            luck_tide_candidate_maps,
            pity_manual_central_only: src.soft_pity.manual_central_only,
            pity_step_bonus: src.soft_pity.step_bonus,
            pity_max_multiplier: src.soft_pity.max_multiplier,
            pity_gold_equip_dry_threshold: src.soft_pity.gold_equip_dry_threshold,
            pity_gold_equip_batch_size: src.soft_pity.gold_equip_batch_size,
            pity_enhance_gem_dry_threshold: src.soft_pity.enhance_gem_dry_threshold,
            pity_enhance_gem_batch_size: src.soft_pity.enhance_gem_batch_size,
            pity_rare_consumable_dry_threshold: src.soft_pity.rare_consumable_dry_threshold,
            pity_rare_consumable_batch_size: src.soft_pity.rare_consumable_batch_size,
        },
    ))
}

