//! formulas.rs — Authoritative stat and combat formulas.
//!
//! Reference:
//!   - docs/gameplay-overview.md §3 (levels, experience, pools)
//!   - originalxlqy2/GameServerMySQL/Src/KsSpc.cpp::GetLevelExp
//!   - originalxlqy2/GameServerMySQL/Src/GameMain.cpp::GetAttackLife
//!   - originalxlqy2/GameServerMySQL/Src/GameMain.cpp::GetMagicLife

use crate::models::{AscClass, PlayerState};
use crate::wu_xing::{heal_multiplier, WuXing};

// ── Stat derivation ───────────────────────────────────────────────────────────

/// `life_max = body × 10 + level × 5 + equip_bonus`  (character.md)
pub fn calc_life_max(body: i32, level: u8, equip_bonus: i32) -> i32 {
    body * 10 + level as i32 * 5 + equip_bonus
}

/// `thew_max = body × 5 + strength × 2`
pub fn calc_thew_max(body: i32, strength: i32) -> i32 {
    body * 5 + strength * 2
}

/// `mana_max = soul × 8 + level × 3`
pub fn calc_mana_max(soul: i32, level: u8) -> i32 {
    soul * 8 + level as i32 * 3
}

/// `physical_attack = strength × 2 + weapon_atk + skill_bonus`
pub fn calc_phys_atk(strength: i32, weapon_atk: i32, skill_bonus: i32) -> i32 {
    strength * 2 + weapon_atk + skill_bonus
}

/// `magic_attack = soul × 2 + offhand_matk + skill_bonus`
pub fn calc_magic_atk(soul: i32, offhand_matk: i32, skill_bonus: i32) -> i32 {
    soul * 2 + offhand_matk + skill_bonus
}

/// `physical_defence = body + armor_def + skill_bonus`
pub fn calc_phys_def(body: i32, armor_def: i32, skill_bonus: i32) -> i32 {
    body + armor_def + skill_bonus
}

/// `accuracy = celerity + accuracy_bonus`
pub fn calc_accuracy(celerity: i32, bonus: i32) -> i32 {
    celerity + bonus
}

/// `dodge = celerity / 2 + dodge_bonus`
pub fn calc_dodge(celerity: i32, bonus: i32) -> i32 {
    celerity / 2 + bonus
}

// ── Experience ────────────────────────────────────────────────────────────────

/// Selected `GameMain.cpp::TopLevel`, indexed by `KsSpc::m_Class`.
pub const SOURCE_TOP_LEVELS: [u8; 6] = [60, 70, 80, 90, 120, 150];

/// Selected `GameServer.inc` `[升级经验]` values for levels 90 through 150.
///
/// Classes four and five use this external table instead of `KsSpc::GetLevelExp`.
/// The value for level 150 is retained for source/data parity even though a
/// class-five player already at 150 rejects a positive award before lookup.
pub const SOURCE_HIGH_ASCENSION_EXP: [i64; 61] = [
    50_000_000,
    55_000_000,
    60_000_000,
    65_000_000,
    70_000_000,
    75_000_000,
    80_000_000,
    85_000_000,
    90_000_000,
    100_000_000,
    120_000_000,
    140_000_000,
    160_000_000,
    180_000_000,
    200_000_000,
    220_000_000,
    240_000_000,
    260_000_000,
    280_000_000,
    300_000_000,
    350_000_000,
    400_000_000,
    450_000_000,
    500_000_000,
    550_000_000,
    600_000_000,
    700_000_000,
    800_000_000,
    900_000_000,
    1_000_000_000,
    1_100_000_000,
    1_200_000_000,
    1_300_000_000,
    1_400_000_000,
    1_500_000_000,
    1_600_000_000,
    1_700_000_000,
    1_800_000_000,
    1_900_000_000,
    2_000_000_000,
    2_100_000_000,
    2_200_000_000,
    2_300_000_000,
    2_400_000_000,
    2_500_000_000,
    2_600_000_000,
    2_700_000_000,
    2_800_000_000,
    2_900_000_000,
    3_000_000_000,
    3_100_000_000,
    3_200_000_000,
    3_300_000_000,
    3_400_000_000,
    3_500_000_000,
    3_600_000_000,
    3_700_000_000,
    3_800_000_000,
    3_900_000_000,
    4_000_000_000,
    5_000_000_000,
];

pub fn source_top_level(asc_class: AscClass) -> u8 {
    SOURCE_TOP_LEVELS[asc_class as usize]
}

/// EXP required to reach the next level from `level`.
///
/// Formula (character.md): `level⁴`
/// - Level 10 → 10,000
/// - Level 50 → 6,250,000
/// - Level 100 → 100,000,000
pub fn exp_for_next_level(level: u8) -> i64 {
    let n = level as i64;
    n * n * n * n
}

/// Cumulative or per-level EXP threshold selected by ascension class.
pub fn exp_for_next_level_at_class(level: u8, asc_class: u8) -> i64 {
    if asc_class >= 4 {
        return level
            .checked_sub(90)
            .and_then(|index| SOURCE_HIGH_ASCENSION_EXP.get(index as usize))
            .copied()
            .unwrap_or(0);
    }
    let base = exp_for_next_level(level);
    if asc_class > 1 {
        base.saturating_mul(1_i64 << asc_class.min(30))
    } else {
        base
    }
}

/// Add exp to a player; returns `(leveled_up, new_level)`.
/// Handles multi-level-up and mirrors `AddSpcExp` (GameMain.cpp:6719), except
/// that levelling stops at the stage cap `TopLevel[m_Class]`.
pub fn add_exp(state: &mut PlayerState, gained: i64) -> (bool, u8) {
    // `AddSpcExp` returns before both mutation and SendSpcExp only for a
    // positive award at the class-specific cap. Zero/negative values retain
    // the ordinary source path.
    if gained > 0 && state.progress.level >= source_top_level(state.profile.asc_class) {
        // 满级经验转元神 (2026-11-19 design decision 3): the award still adds
        // no EXP, but converts to 元神 at `EXP_PER_NUMEN` with a carried
        // remainder. 经验丹 at the cap is refused before reaching here.
        let minted = state.welfare.convert_capped_exp(gained);
        state.progress.numen = state
            .progress
            .numen
            .saturating_add(i32::try_from(minted).unwrap_or(i32::MAX));
        return (false, state.progress.level);
    }
    state.progress.exp += gained;
    let mut leveled = false;
    loop {
        let asc_class = state.profile.asc_class as u8;
        // User decision 2026-11-18 (divergence): the source loop has no cap,
        // so one large award overshoots `TopLevel`. Levelling now stops at
        // the stage cap; the surplus is converted below.
        if state.progress.level >= source_top_level(state.profile.asc_class) {
            break;
        }
        let threshold = exp_for_next_level_at_class(state.progress.level, asc_class);
        if threshold <= 0 || state.progress.exp < threshold {
            break;
        }
        // Classes 0–3 compare cumulative EXP with level^4. Classes 4–5 use
        // per-level external values and subtract each crossed threshold.
        if asc_class >= 4 {
            state.progress.exp -= threshold;
        }
        state.progress.level += 1;
        state.progress.base_pts += 5 + asc_class as i32;
        state.progress.fight_pts += 1;
        // GameMain.cpp:6749 counts already-spent life-skill points
        // (`m_TotalPoint[3]`) toward the level allowance.
        if state
            .progress
            .live_pts
            .saturating_add(state.derived.source_total_points[3])
            < state.progress.level as i32
        {
            state.progress.live_pts += 1;
        }
        leveled = true;
    }
    // Survey fix 2026-11-22: an award that reaches the stage cap converts
    // its overshoot (the EXP above what the cap level holds) to 元神 at the
    // same `EXP_PER_NUMEN` as an award made at the cap, instead of keeping
    // EXP that levels nothing until the next ascension resets it.
    if gained > 0 && leveled && state.progress.level >= source_top_level(state.profile.asc_class) {
        let asc_class = state.profile.asc_class as u8;
        let floor = if asc_class >= 4 {
            0
        } else {
            exp_for_next_level_at_class(state.progress.level - 1, asc_class)
        };
        if state.progress.exp > floor {
            let minted = state.welfare.convert_capped_exp(state.progress.exp - floor);
            state.progress.exp = floor;
            state.progress.numen = state
                .progress
                .numen
                .saturating_add(i32::try_from(minted).unwrap_or(i32::MAX));
        }
    }
    if leveled {
        // `SendSpcState` → the complete `GetSpcState`, then life/thew/mana
        // are refilled to the new maxima.
        recalc_pools(state);
        state.pools.life = state.derived.life_max;
        state.pools.thew = state.derived.thew_max;
        state.pools.mana = state.derived.mana_max;
    }
    (leveled, state.progress.level)
}

/// Recalculate every `GetSpcState` total from the current attributes, level,
/// ascension, flags, and the last equipment aggregate cached by
/// `equipment::recalculate_player`. This is the same calculation that the
/// server's equipment recalculation finishes with.
pub fn recalc_pools(state: &mut PlayerState) {
    let equipment = state.derived.equipment_totals.clone();
    apply_source_character_stats(state, &equipment);
}

/// Source flag slots (`m_Flags`) that `GetSpcState` reads.
pub const SOURCE_FLAG_DOUBLE_ATTACK: usize = 11;
pub const SOURCE_FLAG_DOUBLE_DEFENCE: usize = 12;
pub const SOURCE_FLAG_DOUBLE_LIFE: usize = 14;

/// Equipment-only accumulators of `GetSpcState` (GameMain.cpp:5340+), before
/// the character's own level/attribute/ascension contribution.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceEquipmentTotals {
    pub attack: [i32; 6],
    pub defend: [i32; 6],
    pub accuracy: i32,
    pub dodge: i32,
    pub life_max: i32,
    pub thew_max: i32,
    pub mana_max: i32,
    pub dander_max: i32,
    pub luck: i32,
    pub enhance: [i32; 4],
    pub restore: [i32; 3],
    pub fetch: [i32; 3],
    pub attack_element: WuXing,
    pub defend_element: WuXing,
}

fn source_flag_active(state: &PlayerState, flag: usize) -> bool {
    state.clocks.source_flags.get(flag).copied().unwrap_or(0) > 0
}

/// Finish `GetSpcState`: add the character's profession/level/attribute,
/// ascension, and flag contributions to `equipment` and write every total.
pub fn apply_source_character_stats(state: &mut PlayerState, equipment: &SourceEquipmentTotals) {
    use crate::models::Profession;

    let mut attack = equipment.attack;
    let mut defend = equipment.defend;
    let mut accuracy = equipment.accuracy;
    let mut dodge = equipment.dodge;
    let mut life_max = equipment.life_max;
    let mut thew_max = equipment.thew_max;
    let mut mana_max = equipment.mana_max;
    let mut dander_max = equipment.dander_max;
    let mut enhance = equipment.enhance;

    for value in &mut enhance {
        *value = (*value).max(0);
    }
    let strength = state.progress.strength + enhance[0];
    let celerity = state.progress.celerity + enhance[1];
    let body = state.progress.body + enhance[2];
    let soul = state.progress.soul + enhance[3];
    let level = i32::from(state.progress.level)
        + if state.profile.asc_class == AscClass::Mortal {
            0
        } else {
            60
        };

    accuracy += celerity + level;
    dodge += celerity + level;
    match state.profile.profession {
        Profession::Scholar => {
            attack[0] += 2 + level / 2 + strength / 6;
            defend[0] += 2 + level / 2 + strength / 6;
            attack[1] += 6 + level / 2 + soul / 6;
            defend[1] += 6 + level / 2 + soul / 6;
            life_max += 160 + 20 * level + body;
            thew_max += 50 + 10 * level + strength;
            mana_max += 200 + 35 * level + soul * 2;
        }
        Profession::Taoist => {
            attack[0] += 4 + level / 2 + strength / 6;
            defend[0] += 4 + level / 2 + strength / 6;
            attack[1] += 4 + level / 2 + soul / 6;
            defend[1] += 4 + level / 2 + soul / 6;
            life_max += 160 + 40 * level + body * 2;
            thew_max += 50 + 10 * level + strength;
            mana_max += 200 + 30 * level + soul * 2;
        }
        Profession::None | Profession::Buddhist => {
            // Character creation is not complete yet and historical demo rows
            // use None; Buddhist is the selected source's profession zero and
            // is the fail-safe compatibility formula for those rows.
            attack[0] += 6 + level / 2 + strength / 6;
            defend[0] += 6 + level / 2 + strength / 6;
            attack[1] += 2 + level / 2 + soul / 6;
            defend[1] += 2 + level / 2 + soul / 6;
            life_max += 160 + 30 * level + body * 3;
            thew_max += 200 + 30 * level + strength * 2;
            mana_max += 50 + 10 * level + soul / 3;
        }
    }
    dander_max += life_max;

    let ascension = state.profile.asc_class as u8;
    for (threshold, combat_bonus, pool_bonus) in
        [(1_u8, 60_i32, 200_i32), (2, 80, 260), (3, 100, 300)]
    {
        if ascension > threshold {
            accuracy += combat_bonus;
            dodge += combat_bonus;
            attack[0] += combat_bonus;
            attack[1] += combat_bonus;
            defend[0] += combat_bonus;
            defend[1] += combat_bonus;
            life_max += pool_bonus;
            thew_max += pool_bonus;
            mana_max += pool_bonus;
            dander_max += pool_bonus;
        }
    }

    // Source flags modify the completed character totals. `m_DanderMax` was
    // already derived from the ordinary life total, so FLAG_LIFE doubles only
    // life and deliberately does not double maximum dander.
    if source_flag_active(state, SOURCE_FLAG_DOUBLE_ATTACK) {
        attack[0] = attack[0].saturating_mul(2);
        attack[1] = attack[1].saturating_mul(2);
    }
    if source_flag_active(state, SOURCE_FLAG_DOUBLE_DEFENCE) {
        defend[0] = defend[0].saturating_mul(2);
        defend[1] = defend[1].saturating_mul(2);
    }
    if source_flag_active(state, SOURCE_FLAG_DOUBLE_LIFE) {
        life_max = life_max.saturating_mul(2);
    }

    for value in attack.iter_mut().chain(defend.iter_mut()) {
        *value = (*value).max(0);
    }

    state.derived.phys_atk = attack[0];
    state.derived.magic_atk = attack[1];
    state.derived.fire_atk = attack[2];
    state.derived.lightning_atk = attack[3];
    state.derived.ice_atk = attack[4];
    state.derived.poison_atk = attack[5];
    state.derived.phys_def = defend[0];
    state.derived.magic_def = defend[1];
    state.derived.fire_def = defend[2];
    state.derived.lightning_def = defend[3];
    state.derived.ice_def = defend[4];
    state.derived.poison_def = defend[5];
    state.derived.accuracy = accuracy.max(0);
    state.derived.dodge = dodge.max(0);
    state.derived.life_max = life_max.max(0);
    state.derived.thew_max = thew_max.max(0);
    state.derived.mana_max = mana_max.max(0);
    state.derived.dander_max = dander_max.max(0);
    state.derived.luck = equipment.luck;
    state.derived.wu_xing_atk = equipment.attack_element;
    state.derived.wu_xing_def = equipment.defend_element;
    state.derived.equipment_enhance = enhance;
    state.derived.equipment_restore = equipment.restore;
    state.derived.equipment_fetch = equipment.fetch;
    state.derived.speed = 4;
}

// ── Hit resolution ────────────────────────────────────────────────────────────

/// Result of a single hit calculation.
#[derive(Debug, Clone)]
pub struct HitResult {
    pub damage: i32,
    /// The original physical formula has no independent miss roll. 命中减闪避
    /// is part of the attack value, so this remains false for a resolved hit.
    pub is_miss: bool,
    pub is_crit: bool,
    pub element: WuXing,
    /// True when a beneficial Wu Xing relation increased the pre-clamp result.
    pub element_bonus: bool,
    /// Remaining flat primary-damage shield capacity after this formula. The
    /// source subtracts the pre-shield primary damage from the shield slot.
    pub shield_remaining: i32,
}

/// The six attack/defence slots used by the original `KsNpc` model.
/// Slots 0 and 1 are alternative primary channels; slots 2 through 5 are
/// independently defended additions applied after the primary formula.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DamageChannels {
    pub physical: i32,
    pub magical: i32,
    pub fire: i32,
    pub lightning: i32,
    pub ice: i32,
    pub poison: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimaryDamage {
    Physical,
    Magical,
}

/// Per-level skill attack values. `percent` has the source meaning: only the
/// selected physical/magical primary value scales the actor's base attack;
/// the four elemental values always remain flat additions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SkillDamage {
    pub attack: DamageChannels,
    pub percent: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DamageModifiers {
    pub attacker_rage: bool,
    pub defender_rage: bool,
    pub critical_bonus: i32,
    pub attack_immunity: bool,
    pub wu_immunity: bool,
    pub shield: i32,
    pub attack_wu_bonus: i32,
    pub defend_wu_bonus: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct DamageInput {
    pub attacker_attack: DamageChannels,
    pub defender_defence: DamageChannels,
    pub skill: Option<SkillDamage>,
    pub primary: PrimaryDamage,
    pub accuracy: i32,
    pub dodge: i32,
    pub attacker_level: u8,
    pub defender_level: u8,
    pub defender_life_max: i32,
    pub attacker_element: WuXing,
    pub defender_element: WuXing,
    pub modifiers: DamageModifiers,
}

/// Resolve one source-ordered physical or magical damage event.
pub fn resolve_damage(input: DamageInput, rng: &mut impl rand::Rng) -> HitResult {
    let crit_roll = rng.gen_range(0..=100);
    resolve_damage_with_roll(input, crit_roll)
}

/// Resolve an original-game physical hit.
///
/// Accuracy minus dodge contributes to attack power; there is no separate miss
/// roll. The source critical roll is inclusive `GmRandom(0, 100) < 5`, or
/// 5/101 without a 会心 bonus. Level scaling uses integer division before the
/// floating-point defence factor. Final damage is clamped between the
/// attacker's level and the target's maximum life, in that order.
pub fn resolve_hit(
    phys_atk: i32,
    phys_def: i32,
    accuracy: i32,
    dodge: i32,
    attacker_level: u8,
    defender_level: u8,
    defender_life_max: i32,
    atk_element: WuXing,
    def_element: WuXing,
    rng: &mut impl rand::Rng,
) -> HitResult {
    resolve_damage(
        DamageInput {
            attacker_attack: DamageChannels {
                physical: phys_atk,
                ..DamageChannels::default()
            },
            defender_defence: DamageChannels {
                physical: phys_def,
                ..DamageChannels::default()
            },
            skill: None,
            primary: PrimaryDamage::Physical,
            accuracy,
            dodge,
            attacker_level,
            defender_level,
            defender_life_max,
            attacker_element: atk_element,
            defender_element: def_element,
            modifiers: DamageModifiers::default(),
        },
        rng,
    )
}

#[allow(clippy::too_many_arguments)]
#[cfg(test)]
fn resolve_hit_with_roll(
    phys_atk: i32,
    phys_def: i32,
    accuracy: i32,
    dodge: i32,
    attacker_level: u8,
    defender_level: u8,
    defender_life_max: i32,
    atk_element: WuXing,
    def_element: WuXing,
    crit_roll: i32,
) -> HitResult {
    resolve_damage_with_roll(
        DamageInput {
            attacker_attack: DamageChannels {
                physical: phys_atk,
                ..DamageChannels::default()
            },
            defender_defence: DamageChannels {
                physical: phys_def,
                ..DamageChannels::default()
            },
            skill: None,
            primary: PrimaryDamage::Physical,
            accuracy,
            dodge,
            attacker_level,
            defender_level,
            defender_life_max,
            attacker_element: atk_element,
            defender_element: def_element,
            modifiers: DamageModifiers::default(),
        },
        crit_roll,
    )
}

fn resolve_damage_with_roll(input: DamageInput, crit_roll: i32) -> HitResult {
    let attacker_level = input.attacker_level as i32;
    let defender_level = input.defender_level as i32;
    if input.modifiers.attack_immunity {
        return HitResult {
            damage: attacker_level,
            is_miss: false,
            is_crit: false,
            element: input.attacker_element,
            element_bonus: false,
            shield_remaining: input.modifiers.shield.max(0),
        };
    }
    let (base_attack, primary_defence, skill_primary) = match input.primary {
        PrimaryDamage::Physical => (
            input.attacker_attack.physical,
            input.defender_defence.physical,
            input.skill.map_or(0, |skill| skill.attack.physical),
        ),
        PrimaryDamage::Magical => (
            input.attacker_attack.magical,
            input.defender_defence.magical,
            input.skill.map_or(0, |skill| skill.attack.magical),
        ),
    };
    let skill_attack = match input.skill {
        Some(skill) if skill.percent => skill_primary * base_attack / 100,
        Some(_) => skill_primary,
        None => 0,
    };
    let mut attack = input.accuracy - input.dodge + base_attack + skill_attack;

    if input.modifiers.attacker_rage {
        attack += attack / 10;
    }

    let is_crit = crit_roll < 5 + input.modifiers.critical_bonus;
    if is_crit {
        attack += attack;
    }

    // GetSpcState clamps player defence to zero and source NPC templates are
    // non-negative. Retain that invariant at this shared boundary as well.
    let mut defend = primary_defence.max(0);
    if input.modifiers.defender_rage {
        defend += defend / 5;
    }
    let level_sum = attacker_level + defender_level;
    let level_scaled = if level_sum == 0 {
        0
    } else {
        attack * attacker_level / level_sum
    };
    let defence_weight =
        1.0 - defend as f64 / (defend as f64 + 210.0 + 50.0 * defender_level as f64);
    let primary_damage = (level_scaled as f64 * defence_weight) as i32;
    let mut shield_remaining = input.modifiers.shield.max(0);
    let mut damage = primary_damage;
    if shield_remaining > 0 {
        damage -= shield_remaining;
        shield_remaining = (shield_remaining - primary_damage).max(0);
    }

    let skill_attack = input
        .skill
        .map_or(DamageChannels::default(), |skill| skill.attack);
    for (attacker, skill, defender) in [
        (
            input.attacker_attack.fire,
            skill_attack.fire,
            input.defender_defence.fire,
        ),
        (
            input.attacker_attack.lightning,
            skill_attack.lightning,
            input.defender_defence.lightning,
        ),
        (
            input.attacker_attack.ice,
            skill_attack.ice,
            input.defender_defence.ice,
        ),
        (
            input.attacker_attack.poison,
            skill_attack.poison,
            input.defender_defence.poison,
        ),
    ] {
        let additional = attacker + skill - defender;
        if additional > 0 {
            damage += additional;
        }
    }

    // Preserve the two source Wu Xing branches and their individual integer
    // divisions. A single rational multiplier changes odd-valued results.
    let before_wu_xing = damage;
    if !input.modifiers.wu_immunity {
        if input.attacker_element.conquers() == input.defender_element
            && !matches!(input.attacker_element, WuXing::Unspecified | WuXing::None)
        {
            damage += damage + input.modifiers.attack_wu_bonus;
        } else if input.defender_element.conquers() == input.attacker_element
            && !matches!(input.defender_element, WuXing::Unspecified | WuXing::None)
        {
            damage -= damage / 2;
        }
    }
    if input.attacker_element.generates() == input.defender_element
        && !matches!(input.attacker_element, WuXing::Unspecified | WuXing::None)
    {
        damage -= damage / 4;
    } else if input.defender_element.generates() == input.attacker_element
        && !matches!(input.defender_element, WuXing::Unspecified | WuXing::None)
    {
        damage += damage / 2 - input.modifiers.defend_wu_bonus;
    }
    let element_bonus = damage > before_wu_xing;
    damage = damage.max(attacker_level).min(input.defender_life_max);

    HitResult {
        damage,
        is_miss: false,
        is_crit,
        element: input.attacker_element,
        element_bonus,
        shield_remaining,
    }
}

/// Resolve a healing action with Wu Xing generation bonus.
/// Returns the actual HP restored (clamped to [0, deficit]).
pub fn resolve_heal(
    base_heal: i32,
    healer_elem: WuXing,
    target_elem: WuXing,
    target_life: i32,
    target_max: i32,
) -> i32 {
    let mult = heal_multiplier(healer_elem, target_elem);
    let healed = base_heal * mult / 1000;
    let deficit = (target_max - target_life).max(0);
    healed.min(deficit)
}

// ── Party EXP split ───────────────────────────────────────────────────────────

/// EXP each member receives when the party kills a monster.
///
/// Original shared-mode formula:
///   `boosted = base + base × (n - 1) × 10%`
///   `each = boosted / n`
pub fn party_exp_share(base_exp: i64, party_size: usize) -> i64 {
    if party_size <= 1 {
        return base_exp;
    }
    let n = party_size as i64;
    (base_exp + base_exp * (n - 1) * 10 / 100) / n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn life_max_formula() {
        // body=10, level=5: 10×10 + 5×5 = 125
        assert_eq!(calc_life_max(10, 5, 0), 125);
    }

    #[test]
    fn thew_max_formula() {
        // body=10, str=6: 10×5 + 6×2 = 62
        assert_eq!(calc_thew_max(10, 6), 62);
    }

    #[test]
    fn mana_max_formula() {
        // soul=10, level=5: 10×8 + 5×3 = 95
        assert_eq!(calc_mana_max(10, 5), 95);
    }

    #[test]
    fn exp_for_level_milestones() {
        assert_eq!(exp_for_next_level(10), 10_000);
        assert_eq!(exp_for_next_level(50), 6_250_000);
        assert_eq!(exp_for_next_level(100), 100_000_000);
        assert_eq!(exp_for_next_level_at_class(10, 0), 10_000);
        assert_eq!(exp_for_next_level_at_class(10, 2), 40_000);
        assert_eq!(exp_for_next_level_at_class(10, 4), 0);
        assert_eq!(exp_for_next_level_at_class(90, 4), 50_000_000);
        assert_eq!(exp_for_next_level_at_class(119, 4), 1_000_000_000);
        assert_eq!(exp_for_next_level_at_class(149, 5), 4_000_000_000);
        assert_eq!(exp_for_next_level_at_class(150, 5), 5_000_000_000);
        assert_eq!(exp_for_next_level_at_class(151, 5), 0);
    }

    #[test]
    fn selected_source_caps_and_high_ascension_table_are_exact() {
        assert_eq!(SOURCE_TOP_LEVELS, [60, 70, 80, 90, 120, 150]);
        assert_eq!(
            [
                source_top_level(AscClass::Mortal),
                source_top_level(AscClass::First),
                source_top_level(AscClass::Second),
                source_top_level(AscClass::Third),
                source_top_level(AscClass::Fourth),
                source_top_level(AscClass::Fifth),
            ],
            SOURCE_TOP_LEVELS,
        );

        let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
        let selected = repository.join("Usr/GameServer/GameServer.inc");
        // The original server sources sit beside a private checkout only: the
        // open-source tree checks the declared table above and skips the
        // comparison; XLQY_REQUIRE_PRIVATE_INPUTS=1 makes a missing file fail.
        if !selected.exists() && std::env::var("XLQY_REQUIRE_PRIVATE_INPUTS").as_deref() != Ok("1")
        {
            eprintln!("skipped the source comparison: Usr/GameServer is not checked out");
            return;
        }
        let source = std::fs::read_to_string(selected).expect("selected GameServer.inc");
        let section = source
            .split("[升级经验]")
            .nth(1)
            .expect("selected experience section");
        let parsed = section
            .lines()
            .map(str::trim)
            .take_while(|line| !line.starts_with('['))
            .filter(|line| !line.is_empty())
            .map(|line| {
                let (level, value) = line.split_once('=').expect("selected experience key/value");
                (
                    level.parse::<u8>().expect("selected experience level"),
                    value.parse::<i64>().expect("selected experience value"),
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(parsed.len(), SOURCE_HIGH_ASCENSION_EXP.len());
        assert_eq!(
            parsed,
            SOURCE_HIGH_ASCENSION_EXP
                .iter()
                .enumerate()
                .map(|(index, value)| (90 + index as u8, *value))
                .collect::<Vec<_>>(),
        );
    }

    #[test]
    fn pre_fourth_ascension_exp_is_cumulative_and_level_up_refills() {
        let mut player = PlayerState::default();
        player.pools.life = 1;
        player.pools.thew = 1;
        player.pools.mana = 1;
        let (leveled, level) = add_exp(&mut player, 17);
        assert!(leveled);
        assert_eq!(level, 3);
        assert_eq!(player.progress.exp, 17);
        assert_eq!(player.pools.life, player.derived.life_max);
        assert_eq!(player.pools.thew, player.derived.thew_max);
        assert_eq!(player.pools.mana, player.derived.mana_max);
    }

    #[test]
    fn level_up_life_point_counts_already_spent_life_skill_points() {
        // Arrange
        let mut player = PlayerState {
            // Two points already spent in kind-4 life skills.
            progress: crate::models::PlayerProgress {
                level: 1,
                live_pts: 0,
                ..Default::default()
            },
            derived: crate::models::DerivedStats {
                source_total_points: [0, 0, 0, 2],
                ..Default::default()
            },
            ..PlayerState::default()
        };

        // Act
        let (leveled, level) = add_exp(&mut player, 1);

        // Assert
        assert_eq!((leveled, level), (true, 2));
        assert_eq!(
            player.progress.live_pts, 0,
            "0 + 2 spent is not below level 2"
        );
    }

    #[test]
    fn level_up_recomputes_the_real_source_stats_including_equipment() {
        // Arrange
        let mut player = PlayerState {
            progress: crate::models::PlayerProgress {
                level: 1,
                soul: 30,
                body: 12,
                strength: 6,
                celerity: 8,
                ..Default::default()
            },
            profile: crate::models::PlayerProfile {
                profession: crate::models::Profession::Scholar,
                ..Default::default()
            },
            derived: crate::models::DerivedStats {
                equipment_totals: SourceEquipmentTotals {
                    attack: [40, 0, 0, 0, 0, 0],
                    life_max: 100,
                    ..SourceEquipmentTotals::default()
                },
                ..Default::default()
            },
            ..PlayerState::default()
        };

        // Act
        add_exp(&mut player, 1);

        // Assert
        // Scholar GetSpcState at level 2 plus the cached equipment totals.
        assert_eq!(player.derived.life_max, 100 + 160 + 20 * 2 + 12);
        assert_eq!(player.derived.mana_max, 200 + 35 * 2 + 30 * 2);
        assert_eq!(player.derived.phys_atk, 40 + 2 + 2 / 2 + 6 / 6);
        assert_eq!(player.derived.accuracy, 8 + 2);
        assert_eq!(player.derived.dander_max, player.derived.life_max);
        assert_eq!(player.pools.life, player.derived.life_max);
    }

    #[test]
    fn high_ascension_exp_subtracts_each_threshold_and_honors_positive_caps() {
        let mut fourth = PlayerState {
            profile: crate::models::PlayerProfile {
                asc_class: AscClass::Fourth,
                ..Default::default()
            },
            progress: crate::models::PlayerProgress {
                level: 90,
                exp: 0,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        let (leveled, level) = add_exp(&mut fourth, 110_000_000);
        assert!(leveled);
        assert_eq!(level, 92);
        assert_eq!(fourth.progress.exp, 5_000_000);
        assert_eq!(fourth.progress.base_pts, 18);
        assert_eq!(fourth.progress.fight_pts, 2);

        fourth.progress.level = 120;
        fourth.progress.exp = 77;
        let before = fourth.clone();
        assert_eq!(add_exp(&mut fourth, 100), (false, 120));
        assert_eq!(fourth.progress.exp, before.progress.exp);
        assert_eq!(fourth.progress.base_pts, before.progress.base_pts);
        assert_eq!(add_exp(&mut fourth, -7), (false, 120));
        assert_eq!(fourth.progress.exp, 70);

        let mut fifth = PlayerState {
            profile: crate::models::PlayerProfile {
                asc_class: AscClass::Fifth,
                ..Default::default()
            },
            progress: crate::models::PlayerProgress {
                level: 149,
                exp: 3_999_999_950,
                ..Default::default()
            },
            ..PlayerState::default()
        };
        assert_eq!(add_exp(&mut fifth, 100), (true, 150));
        // Reaching the cap converts the overshoot (cap floor 0 for 4–5飞).
        assert_eq!(
            (fifth.progress.exp, fifth.welfare.cap_exp_remainder),
            (0, 50)
        );
        assert_eq!(add_exp(&mut fifth, 100), (false, 150));
        assert_eq!(
            (fifth.progress.exp, fifth.welfare.cap_exp_remainder),
            (0, 150)
        );
    }

    #[test]
    fn party_exp_solo_unchanged() {
        assert_eq!(party_exp_share(100, 1), 100);
    }

    #[test]
    fn party_exp_two_members_bonus() {
        assert_eq!(party_exp_share(1000, 2), 550);
    }

    #[test]
    fn party_exp_six_members() {
        assert_eq!(party_exp_share(1000, 6), 250);
    }

    #[test]
    fn hit_min_damage_one() {
        let mut rng = rand::rngs::mock::StepRng::new(100, 0);
        let r = resolve_hit(
            5,
            100,
            0,
            0,
            1,
            50,
            1000,
            WuXing::None,
            WuXing::None,
            &mut rng,
        );
        assert!(!r.is_miss);
        assert_eq!(r.damage, 1);
    }

    #[test]
    fn crit_doubles_attack_before_defence() {
        let crit = resolve_hit_with_roll(50, 0, 0, 0, 10, 10, 1000, WuXing::None, WuXing::None, 4);
        assert!(crit.is_crit);
        let normal =
            resolve_hit_with_roll(50, 0, 0, 0, 10, 10, 1000, WuXing::None, WuXing::None, 5);
        assert!(!normal.is_crit);
        assert_eq!(crit.damage, normal.damage * 2);
    }

    #[test]
    fn source_critical_roll_is_inclusive_zero_to_one_hundred() {
        let hit = |roll| {
            resolve_hit_with_roll(50, 0, 0, 0, 10, 10, 1000, WuXing::None, WuXing::None, roll)
        };
        assert!(hit(0).is_crit);
        assert!(hit(4).is_crit);
        assert!(!hit(5).is_crit);
        assert!(!hit(100).is_crit);
    }

    #[test]
    fn accuracy_minus_dodge_changes_damage_without_a_miss_roll() {
        let hit = resolve_hit_with_roll(
            100,
            0,
            20,
            50,
            10,
            10,
            1000,
            WuXing::None,
            WuXing::None,
            100,
        );
        assert!(!hit.is_miss);
        assert_eq!(hit.damage, 35);
    }

    #[test]
    fn level_division_happens_before_floating_defence() {
        let hit = resolve_hit_with_roll(5, 1, 0, 0, 1, 1, 1000, WuXing::None, WuXing::None, 100);
        // (5 * 1 / 2) is truncated to 2 before the defence factor, producing
        // 1. Scaling all three terms as floating point would incorrectly give 2.
        assert_eq!(hit.damage, 1);
    }

    #[test]
    fn defence_uses_the_source_nonlinear_denominator() {
        let hit = resolve_hit_with_roll(
            100,
            1000,
            0,
            0,
            10,
            10,
            1000,
            WuXing::None,
            WuXing::None,
            100,
        );
        assert_eq!(hit.damage, 20);
    }

    #[test]
    fn damage_clamps_to_attacker_level_then_target_maximum_life() {
        let minimum = resolve_hit_with_roll(
            1,
            1000,
            0,
            100,
            10,
            10,
            1000,
            WuXing::None,
            WuXing::None,
            100,
        );
        assert_eq!(minimum.damage, 10);

        let maximum =
            resolve_hit_with_roll(10_000, 0, 0, 0, 10, 1, 123, WuXing::None, WuXing::None, 100);
        assert_eq!(maximum.damage, 123);
    }

    #[test]
    fn conquest_uses_original_double_damage_rule() {
        let normal = resolve_hit_with_roll(
            100,
            0,
            0,
            0,
            10,
            10,
            1000,
            WuXing::Metal,
            WuXing::Metal,
            100,
        );
        let conquest =
            resolve_hit_with_roll(100, 0, 0, 0, 10, 10, 1000, WuXing::Metal, WuXing::Wood, 100);
        assert_eq!(conquest.damage, normal.damage * 2);
    }

    #[test]
    fn wu_xing_relations_keep_source_integer_truncation() {
        let damage =
            |atk, def| resolve_hit_with_roll(102, 0, 0, 0, 10, 10, 1000, atk, def, 100).damage;
        assert_eq!(damage(WuXing::Wood, WuXing::Metal), 26);
        assert_eq!(damage(WuXing::Metal, WuXing::Water), 39);
        assert_eq!(damage(WuXing::Water, WuXing::Metal), 76);
    }

    fn multi_channel_input(primary: PrimaryDamage, percent: bool) -> DamageInput {
        DamageInput {
            attacker_attack: DamageChannels {
                physical: 100,
                magical: 300,
                fire: 40,
                lightning: 5,
                ice: 0,
                poison: 12,
            },
            defender_defence: DamageChannels {
                physical: 0,
                magical: 0,
                fire: 10,
                lightning: 20,
                ice: 0,
                poison: 2,
            },
            skill: Some(SkillDamage {
                attack: DamageChannels {
                    physical: 50,
                    magical: 200,
                    fire: 5,
                    lightning: 20,
                    ice: 7,
                    poison: -20,
                },
                percent,
            }),
            primary,
            accuracy: 0,
            dodge: 0,
            attacker_level: 10,
            defender_level: 10,
            defender_life_max: 10_000,
            attacker_element: WuXing::None,
            defender_element: WuXing::None,
            modifiers: DamageModifiers::default(),
        }
    }

    #[test]
    fn physical_and_magical_primary_channels_are_alternatives() {
        let physical =
            resolve_damage_with_roll(multi_channel_input(PrimaryDamage::Physical, false), 100);
        let magical =
            resolve_damage_with_roll(multi_channel_input(PrimaryDamage::Magical, false), 100);

        // Physical: (100 + 50) / 2 = 75. Secondary: 35 + 5 + 7 = 47.
        assert_eq!(physical.damage, 122);
        // Magical: (300 + 200) / 2 = 250, with the same flat secondaries.
        assert_eq!(magical.damage, 297);
    }

    #[test]
    fn percent_mode_scales_only_the_selected_primary_channel() {
        let mut input = multi_channel_input(PrimaryDamage::Magical, true);
        input.attacker_attack.magical = 200;
        input.skill.as_mut().unwrap().attack.magical = -60;
        input.skill.as_mut().unwrap().attack.fire = 30;
        input.attacker_attack.fire = 10;
        input.defender_defence.fire = 5;
        input.attacker_attack.lightning = 0;
        input.skill.as_mut().unwrap().attack.lightning = 0;
        input.attacker_attack.poison = 0;
        input.skill.as_mut().unwrap().attack.poison = 0;

        let hit = resolve_damage_with_roll(input, 100);
        // Primary: (200 + -60% of 200) / 2 = 40. Fire remains flat: 35.
        // The independent ice skill component remains 7.
        assert_eq!(hit.damage, 82);
    }

    #[test]
    fn critical_doubles_primary_attack_but_not_secondary_components() {
        let normal =
            resolve_damage_with_roll(multi_channel_input(PrimaryDamage::Physical, false), 100);
        let critical =
            resolve_damage_with_roll(multi_channel_input(PrimaryDamage::Physical, false), 4);
        assert_eq!(normal.damage, 122);
        assert_eq!(critical.damage, 197);
    }

    #[test]
    fn wu_xing_is_applied_after_all_secondary_channels() {
        let mut input = multi_channel_input(PrimaryDamage::Physical, false);
        input.attacker_element = WuXing::Metal;
        input.defender_element = WuXing::Wood;
        let hit = resolve_damage_with_roll(input, 100);
        assert_eq!(hit.damage, 244);
        assert!(hit.element_bonus);
    }

    #[test]
    fn attack_immunity_returns_source_level_without_consuming_shield_or_critting() {
        let mut input = multi_channel_input(PrimaryDamage::Physical, false);
        input.modifiers.attack_immunity = true;
        input.modifiers.shield = 77;
        input.modifiers.critical_bonus = 100;
        let hit = resolve_damage_with_roll(input, 0);
        assert_eq!(hit.damage, 10);
        assert_eq!(hit.shield_remaining, 77);
        assert!(!hit.is_crit);
    }

    #[test]
    fn rage_precedes_critical_and_defender_rage_strengthens_defence() {
        let mut input = multi_channel_input(PrimaryDamage::Physical, false);
        input.skill = None;
        input.attacker_attack = DamageChannels {
            physical: 100,
            ..DamageChannels::default()
        };
        input.defender_defence = DamageChannels::default();
        input.modifiers.attacker_rage = true;
        input.modifiers.critical_bonus = 3;
        let enraged_critical = resolve_damage_with_roll(input, 7);
        // 100 + 10% rage, then doubled, then equal-level scaling.
        assert_eq!(enraged_critical.damage, 110);
        assert!(enraged_critical.is_crit);

        input.modifiers = DamageModifiers::default();
        input.defender_defence.physical = 100;
        let normal = resolve_damage_with_roll(input, 100);
        input.modifiers.defender_rage = true;
        let defended = resolve_damage_with_roll(input, 100);
        assert!(defended.damage < normal.damage);
    }

    #[test]
    fn shield_absorbs_only_primary_damage_before_secondary_channels() {
        let mut input = multi_channel_input(PrimaryDamage::Physical, false);
        input.skill = None;
        input.attacker_attack = DamageChannels {
            physical: 100,
            fire: 40,
            ..DamageChannels::default()
        };
        input.defender_defence = DamageChannels {
            fire: 10,
            ..DamageChannels::default()
        };
        input.modifiers.shield = 30;
        let consumed = resolve_damage_with_roll(input, 100);
        // Primary 50 - shield 30, then the independent fire channel adds 30.
        assert_eq!(consumed.damage, 50);
        assert_eq!(consumed.shield_remaining, 0);

        input.modifiers.shield = 80;
        let remaining = resolve_damage_with_roll(input, 100);
        // The secondary channel is not absorbed; final source minimum is level 10.
        assert_eq!(remaining.damage, 10);
        assert_eq!(remaining.shield_remaining, 30);
    }

    #[test]
    fn wu_immunity_only_disables_conquest_and_wu_bonuses_keep_source_order() {
        let mut input = multi_channel_input(PrimaryDamage::Physical, false);
        input.skill = None;
        input.attacker_attack = DamageChannels {
            physical: 100,
            ..DamageChannels::default()
        };
        input.defender_defence = DamageChannels::default();
        input.attacker_element = WuXing::Metal;
        input.defender_element = WuXing::Wood;
        input.modifiers.attack_wu_bonus = 7;
        assert_eq!(resolve_damage_with_roll(input, 100).damage, 107);

        input.modifiers.wu_immunity = true;
        assert_eq!(resolve_damage_with_roll(input, 100).damage, 50);

        // Immunity does not suppress the later generation branch.
        input.attacker_element = WuXing::Metal;
        input.defender_element = WuXing::Water;
        assert_eq!(resolve_damage_with_roll(input, 100).damage, 38);

        input.attacker_element = WuXing::Water;
        input.defender_element = WuXing::Metal;
        input.modifiers.defend_wu_bonus = 5;
        assert_eq!(resolve_damage_with_roll(input, 100).damage, 70);
    }
}
