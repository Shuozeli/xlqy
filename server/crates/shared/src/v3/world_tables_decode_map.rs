//! FlatBuffers decoders for `v3.map_policy` and `v3.dynamic_rates`.

use super::config::*;
use super::drop_levels::DropLevelGroup;
use super::world_tables_decode::{map_track, s, sv};
use crate::world_tables_fb as fb;

pub(super) fn decode_map_policy(t: fb::V3MapPolicyTable<'_>) -> Result<MapPolicyConfig, String> {
    let d = t.default_policy().ok_or("missing v3.map_policy.default_policy")?;
    let default_policy = MapPolicyDefault {
        track: map_track(d.track()),
        allow_afk: d.allow_afk(),
        allow_death_immunity: d.allow_death_immunity(),
        allow_gathering: d.allow_gathering(),
        allow_wild_pet_capture: d.allow_wild_pet_capture(),
        land_scroll_selectable: d.land_scroll_selectable(),
        difficulty_tier: d.difficulty_tier(),
        tier_label: s(d.tier_label()),
        recommended_cp_min: d.recommended_cp_min(),
        recommended_cp_optimal: d.recommended_cp_optimal(),
        scale_monsters: d.scale_monsters(),
        monster_target_level: d.monster_target_level(),
        normal_monster_hp: d.normal_monster_hp(),
        normal_monster_atk: d.normal_monster_atk(),
        normal_monster_def: d.normal_monster_def(),
        no_numen_from_level: d.has_no_numen_from_level().then_some(d.no_numen_from_level()),
        equip_drop_mult: d.equip_drop_mult(),
        gold_affix_mult: d.gold_affix_mult(),
        rare_drop_mult: d.rare_drop_mult(),
        material_tier_label: s(d.material_tier_label()),
    };
    let maps = t
        .maps()
        .map(|v| {
            v.iter()
                .map(|m| {
                    let ent = m.entrance().map(|p| [p.x(), p.y()]).unwrap_or([640, 480]);
                    MapPolicyEntry {
                        map_name: s(m.map_name()),
                        track: map_track(m.track()),
                        allow_afk: m.allow_afk(),
                        allow_death_immunity: m.allow_death_immunity(),
                        allow_gathering: m.allow_gathering(),
                        allow_wild_pet_capture: m.allow_wild_pet_capture(),
                        land_scroll_selectable: m.land_scroll_selectable(),
                        entrance: ent,
                        difficulty_tier: m.difficulty_tier(),
                        tier_label: s(m.tier_label()),
                        recommended_cp_min: m.recommended_cp_min(),
                        recommended_cp_optimal: m.recommended_cp_optimal(),
                        scale_monsters: m.scale_monsters(),
                        monster_target_level: m.monster_target_level(),
                        normal_monster_hp: m.normal_monster_hp(),
                        normal_monster_atk: m.normal_monster_atk(),
                        normal_monster_def: m.normal_monster_def(),
                        no_numen_from_level: m
                            .has_no_numen_from_level()
                            .then_some(m.no_numen_from_level()),
                        equip_drop_mult: m.equip_drop_mult(),
                        gold_affix_mult: m.gold_affix_mult(),
                        rare_drop_mult: m.rare_drop_mult(),
                        material_tier_label: s(m.material_tier_label()),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let drop_level_groups = t
        .drop_level_groups()
        .map(|v| {
            v.iter()
                .map(|g| DropLevelGroup {
                    id: s(g.id()),
                    highest_level: g.has_highest_level().then_some(g.highest_level()),
                    maps: sv(g.maps()),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(MapPolicyConfig {
        schema_version: t.schema_version(),
        default_policy,
        underpower_pressure: UnderpowerPressureConfig {
            enabled: t.pressure_enabled(),
            threshold_ratio: t.pressure_threshold_ratio(),
            max_incoming_damage_mult: t.pressure_max_incoming_mult(),
            min_outgoing_damage_mult: t.pressure_min_outgoing_mult(),
        },
        monster_offence: MonsterOffenceConfig {
            max_accuracy_pct: t.offence_max_accuracy_pct(),
            max_element_attack_pct: t.offence_max_element_attack_pct(),
        },
        drop_level_groups,
        maps,
    })
}

fn decode_period(p: fb::RatePeriodTable<'_>) -> RatePeriodConfig {
    RatePeriodConfig {
        label: s(p.label()),
        equip_drop_mult: p.equip_drop_mult(),
        gold_affix_mult: p.gold_affix_mult(),
        rare_drop_mult: p.rare_drop_mult(),
        boss_respawn_mult: p.boss_respawn_mult(),
        bonus_beast_token_chance: p.bonus_beast_token_chance(),
    }
}

pub(super) fn decode_dynamic_rates(
    t: fb::V3DynamicRatesTable<'_>,
) -> Result<DynamicRatesConfig, String> {
    let wd = decode_period(t.weekday().ok_or("missing v3.dynamic_rates.weekday")?);
    let pt = t.prime_time().ok_or("missing v3.dynamic_rates.prime_time")?;
    let we = decode_period(t.weekend().ok_or("missing v3.dynamic_rates.weekend")?);
    let ho = t.holiday().ok_or("missing v3.dynamic_rates.holiday")?;
    Ok(DynamicRatesConfig {
        schema_version: t.schema_version(),
        timezone_offset_hours: t.timezone_offset_hours(),
        caps: DynamicRateCaps {
            max_equip_drop_rate: t.cap_max_equip_drop_rate(),
            max_gold_affix_rate: t.cap_max_gold_affix_rate(),
            max_rare_drop_multiplier: t.cap_max_rare_drop_multiplier(),
        },
        schedules: DynamicRateSchedules {
            weekday: wd,
            prime_time: PrimeTimeConfig {
                label: s(pt.label()),
                start_hour: t.prime_start_hour(),
                end_hour: t.prime_end_hour(),
                equip_drop_mult: pt.equip_drop_mult(),
                gold_affix_mult: pt.gold_affix_mult(),
                rare_drop_mult: pt.rare_drop_mult(),
                boss_respawn_mult: pt.boss_respawn_mult(),
                bonus_beast_token_chance: pt.bonus_beast_token_chance(),
            },
            weekend: we,
            holiday: HolidayRateConfig {
                label: s(ho.label()),
                equip_drop_mult: ho.equip_drop_mult(),
                gold_affix_mult: ho.gold_affix_mult(),
                rare_drop_mult: ho.rare_drop_mult(),
                boss_respawn_mult: ho.boss_respawn_mult(),
                bonus_beast_token_chance: ho.bonus_beast_token_chance(),
                dates_mm_dd: sv(t.holiday_dates_mm_dd()),
            },
        },
        luck_tide: LuckTideConfig {
            interval_minutes: t.luck_tide_interval_minutes(),
            active_map_count: t.luck_tide_active_map_count() as usize,
            gold_affix_mult: t.luck_tide_gold_affix_mult(),
            rare_drop_mult: t.luck_tide_rare_drop_mult(),
            elite_respawn_speedup: t.luck_tide_elite_respawn_speedup(),
            candidate_maps: sv(t.luck_tide_candidate_maps()),
        },
        soft_pity: SoftPityConfig {
            manual_central_only: t.pity_manual_central_only(),
            step_bonus: t.pity_step_bonus(),
            max_multiplier: t.pity_max_multiplier(),
            gold_equip_dry_threshold: t.pity_gold_equip_dry_threshold(),
            gold_equip_batch_size: t.pity_gold_equip_batch_size(),
            enhance_gem_dry_threshold: t.pity_enhance_gem_dry_threshold(),
            enhance_gem_batch_size: t.pity_enhance_gem_batch_size(),
            rare_consumable_dry_threshold: t.pity_rare_consumable_dry_threshold(),
            rare_consumable_batch_size: t.pity_rare_consumable_batch_size(),
        },
    })
}
