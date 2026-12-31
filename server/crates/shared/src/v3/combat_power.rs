//! XLQY 3.0 Combat Power (战力评分), Authoritative Map Difficulty Scaling,
//! Underpower Pressure, and Tiered Map Recommendations.
//!
//! All thresholds, monster baselines, underpower multipliers, and reward bonuses
//! are driven by hot-reloadable `data/v3` map policy declarations.

use crate::v3::config::{
    MapPolicyConfig, MapPolicyEntry, MapTrack, MonsterOffenceConfig, UnderpowerPressureConfig,
};

#[derive(Debug, Clone, Default)]
pub struct CombatPowerInput {
    pub level: u8,
    pub phys_atk: i32,
    pub mag_atk: i32,
    pub phys_def: i32,
    pub mag_def: i32,
    pub life_max: i32,
    pub accuracy: i32,
    pub dodge: i32,
    pub elem_atk: i32,
    pub elem_def: i32,
    pub crit_pct: f64,
    pub lifesteal_pct: f64,
    pub dmg_reduce_pct: f64,
    pub boss_dmg_pct: f64,
    /// Number of equipped V3 innate gold affixes + active 24h enchants (for transparent gear sub-score).
    pub gold_affix_count: u32,
    pub active_24h_enchants: u32,
    /// Active pet tier score (`0` none, `300..32000` by rarity/level/stars/mythic).
    pub pet_score: u64,
    /// Active mount + title collection score.
    pub mount_title_score: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CombatPowerBreakdown {
    pub total_cp: u64,
    pub offense_score: u64,
    pub survival_score: u64,
    pub gear_score: u64,
    pub pet_score: u64,
    pub mount_title_score: u64,
    pub realm_label: String,
    pub advice: String,
}

/// Physics-linear Combat Power calculation matching `formulas.rs` combat scaling:
/// `2x Combat Power ≈ 2x real combat effectiveness` (no quadratic DEF bloat).
pub fn compute_combat_power(inp: &CombatPowerInput) -> CombatPowerBreakdown {
    let lv = f64::from(inp.level.max(1));
    let main_atk = f64::from(inp.phys_atk.max(inp.mag_atk).max(0));
    let avg_def = 0.5 * f64::from(inp.phys_def.max(0) + inp.mag_def.max(0));
    let hp = f64::from(inp.life_max.max(1));
    let acc = f64::from(inp.accuracy.max(0));
    let dodge = f64::from(inp.dodge.max(0));
    let elem_atk = f64::from(inp.elem_atk.max(0));
    let elem_def = f64::from(inp.elem_def.max(0));

    let crit_mult = 1.0 + inp.crit_pct.clamp(0.0, 80.0) / 100.0;
    let boss_mult = 1.0 + 0.30 * inp.boss_dmg_pct.clamp(0.0, 100.0) / 100.0;
    let offense = (main_atk + 0.35 * acc + 0.65 * elem_atk) * crit_mult * boss_mult;

    let def_denom = 210.0 + 50.0 * lv;
    let eff_tough = (hp * (avg_def + def_denom)).sqrt() * 0.45;
    let dr_div = (1.0 - inp.dmg_reduce_pct.clamp(0.0, 50.0) / 100.0).max(0.40);
    let survival = (eff_tough + 0.35 * dodge + 0.45 * elem_def) / dr_div;

    let sustain = 1.0 + inp.lifesteal_pct.clamp(0.0, 30.0) * 0.015;
    let core = (0.55 * offense + 0.45 * survival) * sustain;

    // V3 gear affix & 24h enchant contribution (transparent, meaningful boost).
    let gear_bonus = u64::from(inp.gold_affix_count) * 1_200
        + u64::from(inp.active_24h_enchants) * 2_800;

    let offense_score = offense.round().max(0.0) as u64;
    let survival_score = survival.round().max(0.0) as u64;
    let total_cp = (core.round().max(0.0) as u64)
        .saturating_add(gear_bonus)
        .saturating_add(inp.pet_score)
        .saturating_add(inp.mount_title_score);

    let realm_label = realm_label_for_cp(total_cp).to_string();
    let advice = diagnose_weakest_link(
        total_cp,
        offense_score,
        survival_score,
        inp.active_24h_enchants,
        inp.pet_score,
        inp.mount_title_score,
    );

    CombatPowerBreakdown {
        total_cp,
        offense_score,
        survival_score,
        gear_score: gear_bonus,
        pet_score: inp.pet_score,
        mount_title_score: inp.mount_title_score,
        realm_label,
        advice,
    }
}

pub fn realm_label_for_cp(cp: u64) -> &'static str {
    match cp {
        0..=3_999 => crate::tr!("炼气初成"),
        4_000..=9_999 => crate::tr!("筑基圆满"),
        10_000..=23_999 => crate::tr!("金丹大道"),
        24_000..=51_999 => crate::tr!("元婴出窍"),
        52_000..=104_999 => crate::tr!("化神境"),
        105_000..=194_999 => crate::tr!("渡劫尊者"),
        _ => crate::tr!("大乘仙尊"),
    }
}

fn diagnose_weakest_link(
    total_cp: u64,
    offense: u64,
    survival: u64,
    enchants: u32,
    pet_score: u64,
    mount_title: u64,
) -> String {
    if total_cp < 4_000 {
        return crate::tr!("先在华东挂机凑齐法器+3，快速突破 4千 战力进军华东深处").to_string();
    }
    if survival * 100 < offense.max(1) * 58 {
        return crate::tr!("当前身板偏脆，建议强化防具/镶嵌气血宝石或服用钢体丹·强命丹").to_string();
    }
    if offense * 100 < survival.max(1) * 72 {
        return crate::tr!("当前输出偏低，建议强化升星主武器或开启 24h「破军」临时附魔").to_string();
    }
    if total_cp >= 10_000 && enchants == 0 {
        return crate::tr!("尚未开启 24h 临时附魔：附魔武器/护甲可直接提升 3千~1.2万 实战战力").to_string();
    }
    if total_cp >= 20_000 && pet_score < 2_500 {
        return crate::tr!("灵宠助力偏弱：攒「天兽令」抽取珍稀/传世神兽并激活单宠灵泉").to_string();
    }
    if total_cp >= 45_000 && mount_title < 2_000 {
        return crate::tr!("建议征讨 5 稀有世界Boss 夺特殊属性坐骑，并收集称号图鉴叠加被动").to_string();
    }
    crate::tr!("各项战力均衡扎实，可按推荐前往高一档华中图冲刺高倍金词条与神器！").to_string()
}

/// Difficulty readiness badge for comparing player CP against a map's recommended band.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum MapDifficultyStatus {
    /// 🟢 轻松割草 (`cp >= 1.30 * optimal`)
    EasyFarm = 0,
    /// 🔵 黄金推荐 (`cp >= min && cp < 1.30 * optimal`)
    Recommended = 1,
    /// 🟡 越级高压 (`0.68 * min <= cp < min`)
    Stretch = 2,
    /// 🔴 极度危险 (`cp < 0.68 * min`)
    Danger = 3,
}

pub fn assess_map_for_cp(cp: u64, policy: &MapPolicyEntry) -> MapDifficultyStatus {
    if policy.recommended_cp_min == 0 || policy.track == MapTrack::City {
        return MapDifficultyStatus::EasyFarm;
    }
    let min_cp = policy.recommended_cp_min;
    let opt_cp = policy.recommended_cp_optimal.max(min_cp);
    let easy_cut = ((opt_cp as f64) * 1.30).round() as u64;
    let stretch_cut = ((min_cp as f64) * 0.68).round() as u64;
    if cp >= easy_cut {
        MapDifficultyStatus::EasyFarm
    } else if cp >= min_cp {
        MapDifficultyStatus::Recommended
    } else if cp >= stretch_cut {
        MapDifficultyStatus::Stretch
    } else {
        MapDifficultyStatus::Danger
    }
}

/// Compute authoritative combat pressure multipliers `(outgoing_mult, incoming_mult)`
/// when a player fights on a map significantly above their Combat Power.
///
/// Prevents under-geared players from cheesing high-tier Central China / Abyss maps
/// while leaving properly-geared players (`cp >= threshold_ratio * recommended_cp_min`)
/// at exact `(1.0, 1.0)`.
pub fn underpower_combat_multipliers(
    player_cp: u64,
    policy: &MapPolicyEntry,
    pressure: &UnderpowerPressureConfig,
) -> (f64, f64) {
    if !pressure.enabled
        || policy.recommended_cp_min == 0
        || policy.track == MapTrack::City
        || !policy.scale_monsters
    {
        return (1.0, 1.0);
    }
    let threshold = (policy.recommended_cp_min as f64) * pressure.threshold_ratio.clamp(0.1, 1.0);
    if threshold <= 0.0 || (player_cp as f64) >= threshold {
        return (1.0, 1.0);
    }
    // `deficit` in (0.0, 1.0]: 0 at threshold, 1 at CP == 0.
    let deficit = (1.0 - (player_cp as f64) / threshold).clamp(0.0, 1.0);
    let incoming_mult = 1.0 + deficit * (pressure.max_incoming_damage_mult.max(1.0) - 1.0);
    let min_out = pressure.min_outgoing_damage_mult.clamp(0.05, 1.0);
    let outgoing_mult = (1.0 - deficit * (1.0 - min_out)).clamp(min_out, 1.0);
    (outgoing_mult, incoming_mult)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScaledMonsterStats {
    pub level: u8,
    pub life_max: i32,
    pub phys_atk: i32,
    pub magic_atk: i32,
    pub phys_def: i32,
    pub magic_def: i32,
    pub accuracy: i32,
    pub dodge: i32,
    /// Fire, lightning, ice and poison.
    pub element_atk: [i32; 4],
    pub exp_reward: i64,
}

/// `elements` as they are, or made smaller in proportion to add up to `most`.
fn elements_up_to(elements: [i32; 4], most: i32) -> [i32; 4] {
    let whole: i64 = elements.iter().map(|value| i64::from((*value).max(0))).sum();
    if whole <= i64::from(most) {
        return elements;
    }
    elements.map(|value| (i64::from(value.max(0)) * i64::from(most) / whole) as i32)
}

/// Authoritatively scale a hostile monster's template stats according to its map's
/// hot-reloadable tier baseline (`data/v3` map policy) and its original `source_class`
/// (`0` normal, `1` blue elite, `2` red elite, `>=3` map boss).
#[allow(clippy::too_many_arguments)]
pub fn scale_monster_for_map(
    policy: &MapPolicyEntry,
    offence: &MonsterOffenceConfig,
    source_class: u8,
    template_name: &str,
    base_level: u8,
    base_hp: i32,
    base_phys_atk: i32,
    base_mag_atk: i32,
    base_phys_def: i32,
    base_mag_def: i32,
    base_acc: i32,
    base_dodge: i32,
    base_elements: [i32; 4],
    base_exp: i64,
) -> ScaledMonsterStats {
    if !policy.scale_monsters || policy.normal_monster_hp <= 0 || policy.normal_monster_atk <= 0 {
        return ScaledMonsterStats {
            level: base_level,
            life_max: base_hp,
            phys_atk: base_phys_atk,
            magic_atk: base_mag_atk,
            phys_def: base_phys_def,
            magic_def: base_mag_def,
            accuracy: base_acc,
            dodge: base_dodge,
            element_atk: base_elements,
            exp_reward: base_exp,
        };
    }

    // Class multipliers: keep clear hierarchy between White -> Blue Elite -> Red Elite -> Map Boss.
    let (hp_cls, atk_cls, def_cls, lv_bonus, exp_cls) = match source_class {
        0 => (1.00_f64, 1.00_f64, 1.00_f64, 0u8, 1.00_f64),
        1 => (2.60_f64, 1.38_f64, 1.35_f64, 3u8, 2.80_f64),
        2 => (5.50_f64, 1.80_f64, 1.68_f64, 6u8, 6.00_f64),
        _ => (12.0_f64, 2.35_f64, 2.05_f64, 10u8, 15.0_f64),
    };

    // Deterministic subtle organic variation (0.91..=1.10) per monster species so mobs feel distinct.
    let mut hash: u32 = 2166136261;
    for b in template_name.bytes() {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(16777619);
    }
    let flavor = 0.91 + ((hash % 20) as f64) * 0.01;

    let target_lv = policy
        .monster_target_level
        .saturating_add(lv_bonus)
        .max(base_level)
        .min(155);

    let life_max = ((policy.normal_monster_hp as f64) * hp_cls * flavor)
        .round()
        .clamp(1.0, 200_000_000.0) as i32;

    let target_atk = ((policy.normal_monster_atk as f64) * atk_cls * flavor)
        .round()
        .clamp(1.0, 20_000_000.0) as i32;
    let target_def = ((policy.normal_monster_def as f64) * def_cls * flavor)
        .round()
        .clamp(1.0, 5_000_000.0) as i32;

    // Preserve whether a monster leans physical or magical from its original template ratio.
    let (phys_atk, magic_atk) = if base_mag_atk > base_phys_atk {
        (((target_atk as f64) * 0.85).round() as i32, target_atk)
    } else {
        (target_atk, ((target_atk as f64) * 0.90).round() as i32)
    };
    let (phys_def, magic_def) = if base_mag_def > base_phys_def {
        (((target_def as f64) * 0.90).round() as i32, target_def)
    } else {
        (target_def, ((target_def as f64) * 0.92).round() as i32)
    };

    // Accuracy & dodge scale cleanly with tier so high-tier mobs reliably pressure under-leveled players.
    let tier_f = f64::from(policy.difficulty_tier.max(1));
    let part = |percent: u32| (f64::from(target_atk) * f64::from(percent) / 100.0).round() as i32;
    let accuracy = base_acc
        .max((350.0 * tier_f * atk_cls).round() as i32)
        .min(part(offence.max_accuracy_pct));
    let element_atk = elements_up_to(base_elements, part(offence.max_element_attack_pct));
    let dodge = base_dodge.max((180.0 * tier_f * def_cls).round() as i32);

    // Reward higher EXP cleanly on tougher scaled maps.
    let exp_tier_mult = 1.0 + (tier_f - 1.0) * 0.85;
    let exp_reward = ((base_exp.max(40) as f64) * exp_tier_mult * exp_cls)
        .round()
        .clamp(1.0, 50_000_000.0) as i64;

    ScaledMonsterStats {
        level: target_lv,
        life_max,
        phys_atk,
        magic_atk,
        phys_def,
        magic_def,
        accuracy,
        dodge,
        element_atk,
        exp_reward,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapRecommendationRow {
    pub map_name: String,
    pub track: MapTrack,
    pub difficulty_tier: u8,
    pub tier_label: String,
    pub recommended_cp_min: u64,
    pub recommended_cp_optimal: u64,
    pub status: MapDifficultyStatus,
    pub equip_drop_mult: f64,
    pub gold_affix_mult: f64,
    pub rare_drop_mult: f64,
    pub material_tier_label: String,
    pub land_scroll_selectable: bool,
    pub entrance: [i32; 2],
}

/// Build the full tiered map ladder with live suitability assessment for the player's CP.
pub fn build_map_recommendations(cp: u64, cfg: &MapPolicyConfig) -> Vec<MapRecommendationRow> {
    let mut rows: Vec<MapRecommendationRow> = cfg
        .maps
        .iter()
        .filter(|m| m.track != MapTrack::City)
        .map(|m| MapRecommendationRow {
            map_name: m.map_name.clone(),
            track: m.track,
            difficulty_tier: m.difficulty_tier,
            tier_label: m.tier_label.clone(),
            recommended_cp_min: m.recommended_cp_min,
            recommended_cp_optimal: m.recommended_cp_optimal,
            status: assess_map_for_cp(cp, m),
            equip_drop_mult: m.equip_drop_mult,
            gold_affix_mult: m.gold_affix_mult,
            rare_drop_mult: m.rare_drop_mult,
            material_tier_label: m.material_tier_label.clone(),
            land_scroll_selectable: m.land_scroll_selectable,
            entrance: m.entrance,
        })
        .collect();
    rows.sort_by_key(|r| (r.difficulty_tier, r.recommended_cp_min));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v3::config::V3ConfigBundle;
    use std::path::PathBuf;

    fn repo_cfg() -> V3ConfigBundle {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data/v3");
        V3ConfigBundle::load_from_dir(&dir).expect("load v3 configs")
    }

    #[test]
    fn combat_power_scales_linearly_across_all_progression_milestones() {
        let starter = compute_combat_power(&CombatPowerInput {
            level: 65,
            phys_atk: 1_200,
            mag_atk: 1_200,
            phys_def: 1_000,
            mag_def: 1_000,
            life_max: 4_500,
            accuracy: 600,
            dodge: 350,
            elem_atk: 120,
            elem_def: 100,
            crit_pct: 5.0,
            pet_score: 300,
            mount_title_score: 100,
            ..Default::default()
        });
        let mid_central = compute_combat_power(&CombatPowerInput {
            level: 110,
            phys_atk: 16_500,
            mag_atk: 16_500,
            phys_def: 15_000,
            mag_def: 15_000,
            life_max: 60_000,
            accuracy: 3_600,
            dodge: 2_200,
            elem_atk: 2_200,
            elem_def: 1_900,
            crit_pct: 22.0,
            lifesteal_pct: 6.0,
            dmg_reduce_pct: 8.0,
            boss_dmg_pct: 8.0,
            gold_affix_count: 4,
            active_24h_enchants: 1,
            pet_score: 4_500,
            mount_title_score: 3_600,
        });
        let abyss_god = compute_combat_power(&CombatPowerInput {
            level: 150,
            phys_atk: 128_000,
            mag_atk: 128_000,
            phys_def: 115_000,
            mag_def: 115_000,
            life_max: 400_000,
            accuracy: 14_000,
            dodge: 9_000,
            elem_atk: 18_000,
            elem_def: 15_000,
            crit_pct: 56.0,
            lifesteal_pct: 20.0,
            dmg_reduce_pct: 28.0,
            boss_dmg_pct: 36.0,
            gold_affix_count: 14,
            active_24h_enchants: 4,
            pet_score: 32_000,
            mount_title_score: 27_000,
        });
        assert!(starter.total_cp >= 1_500 && starter.total_cp <= 4_000, "starter={starter:?}");
        assert!(mid_central.total_cp >= 28_000 && mid_central.total_cp <= 52_000, "mid={mid_central:?}");
        assert!(abyss_god.total_cp >= 280_000 && abyss_god.total_cp <= 450_000, "god={abyss_god:?}");
        assert_eq!(starter.realm_label, "炼气初成");
        assert_eq!(mid_central.realm_label, "元婴出窍");
        assert_eq!(abyss_god.realm_label, "大乘仙尊");
    }

    /// Accuracy and element attacks of a monster with 1,000 attack.
    fn offence_of(accuracy: i32, elements: [i32; 4]) -> (i32, [i32; 4]) {
        let mut policy = repo_cfg().policy_for_map("七星洞二层");
        policy.normal_monster_atk = 1_000;
        let offence = MonsterOffenceConfig { max_accuracy_pct: 40, max_element_attack_pct: 6 };
        let monster = scale_monster_for_map(
            &policy, &offence, 0, "测试妖魔", 60, 5_000, 900, 800, 3_000, 3_000, accuracy, 100, elements, 80,
        );
        // The species' own variation: 0.91 to 1.10.
        assert!((910..=1_100).contains(&monster.phys_atk));
        (monster.accuracy * 1_000 / monster.phys_atk, monster.element_atk)
    }

    #[test]
    fn what_armour_does_not_stop_follows_the_attack_of_the_map() {
        // Act
        let (accuracy, strong) = offence_of(5_000, [300, 300, 300, 0]);
        let (_, weak) = offence_of(100, [0, 40, 0, 0]);

        // Assert
        assert!((398..=401).contains(&accuracy), "{accuracy}");
        assert!(strong[0] == strong[1] && strong[1] == strong[2] && strong[3] == 0);
        assert!((50..=66).contains(&strong.iter().sum::<i32>()), "{strong:?}");
        assert_eq!(weak, [0, 40, 0, 0], "a weak element stays what it is");
    }

    #[test]
    fn central_china_maps_form_strict_five_tier_difficulty_and_reward_ladder() {
        let cfg = repo_cfg();
        let chain = ["桐柏山", "巫山", "武当山", "衡山山洞", "万邪岭"];
        let mut prev_hp = 0;
        let mut prev_atk = 0;
        let mut prev_cp = 0;
        let mut prev_drop = 0.0_f64;

        for map_name in chain {
            let pol = cfg.policy_for_map(map_name);
            assert!(pol.scale_monsters, "{map_name} must scale monsters");
            let scaled = scale_monster_for_map(&pol, &cfg.map_policy.monster_offence, 0, "测试妖魔", 60, 5_000, 900, 800, 3_000, 3_000, 200, 100, [0; 4], 80);
            assert!(scaled.life_max > prev_hp, "{map_name} HP must strictly exceed previous tier");
            assert!(scaled.phys_atk > prev_atk, "{map_name} ATK must strictly exceed previous tier");
            assert!(pol.recommended_cp_min > prev_cp, "{map_name} recommended CP must strictly rise");
            assert!(pol.equip_drop_mult >= prev_drop, "{map_name} drop mult must rise");
            prev_hp = scaled.life_max;
            prev_atk = scaled.phys_atk;
            prev_cp = pol.recommended_cp_min;
            prev_drop = pol.equip_drop_mult;
        }

        // Legacy weak 桐柏山秘道二层 (22k HP / 4k ATK) is strictly elevated to 中4·华中险境.
        let tb2 = cfg.policy_for_map("桐柏山秘道二层");
        let tb2_mob = scale_monster_for_map(&tb2, &cfg.map_policy.monster_offence, 0, "断狱无常", 60, 22_104, 4_014, 4_014, 14_670, 14_670, 300, 200, [0; 4], 80);
        assert_eq!(tb2.difficulty_tier, 6);
        assert!(tb2_mob.life_max * 10 >= tb2.normal_monster_hp * 9);
        assert!(tb2_mob.phys_atk * 10 >= tb2.normal_monster_atk * 9);

        // A 15,000 CP (中1) player is weaker in 中4 衡山山洞, within the limits of the settings.
        let hsd = cfg.policy_for_map("衡山山洞");
        assert_eq!(assess_map_for_cp(15_000, &hsd), MapDifficultyStatus::Danger);
        let (out_m, in_m) = underpower_combat_multipliers(15_000, &hsd, &cfg.map_policy.underpower_pressure);
        let pressure = &cfg.map_policy.underpower_pressure;
        assert!((pressure.min_outgoing_damage_mult..0.85).contains(&out_m), "{out_m}");
        assert!(in_m > 1.2 && in_m <= pressure.max_incoming_damage_mult, "{in_m}");

        // Properly geared player on 中1 桐柏山 takes exact 1.0x / 1.0x.
        let tb = cfg.policy_for_map("桐柏山");
        assert_eq!(assess_map_for_cp(25_000, &tb), MapDifficultyStatus::Recommended);
        assert_eq!(
            underpower_combat_multipliers(25_000, &tb, &cfg.map_policy.underpower_pressure),
            (1.0, 1.0)
        );
    }
}
