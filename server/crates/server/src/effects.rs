//! Source-ordered transient skill effects.
//!
//! The selected Windows server does not model buffs as independent generic
//! objects.  It owns 31 shared numeric `m_Effect` slots, 23 `m_StateEffect`
//! slots, and one `m_LastTimer` per learned skill.  This module keeps those
//! replacement/expiry rules explicit so overlapping skills cannot silently
//! acquire modern stacking semantics.

use crate::skills::{
    source_skill_function, SkillCatalogue, SkillLevel, SkillTemplate, SourceSkillFunction,
};
use xlqy3_shared::{
    formulas::DamageChannels,
    models::{NpcInstance, PlayerState, RuntimeEffects},
    wu_xing::WuXing,
};

mod received;
use received::StatusOutcome;

pub const VALUE_ACCURACY: usize = 2;
pub const VALUE_DODGE: usize = 3;
pub const VALUE_SUPER: usize = 4;
pub const VALUE_REBOUND_MAGIC: usize = 6;
pub const VALUE_REBOUND_ATTACK: usize = 7;
pub const VALUE_LOWER_ATTACK: usize = 8;
pub const VALUE_LOWER_DEFEND: usize = 9;
pub const VALUE_LOWER_ACCURACY: usize = 10;
pub const VALUE_LOWER_DODGE: usize = 11;
pub const VALUE_SUCK: usize = 12;
pub const VALUE_SUCK_LIFE: usize = 13;
pub const VALUE_SUCK_MANA: usize = 14;
pub const VALUE_ATTACK_WU: usize = 15;
pub const VALUE_DEFEND_WU: usize = 16;
pub const VALUE_MANA_LIFE: usize = 17;
pub const VALUE_THEW_LIFE: usize = 18;
pub const VALUE_RECOVER_LIFE: usize = 19;
pub const VALUE_RECOVER_THEW: usize = 20;
pub const VALUE_RECOVER_MANA: usize = 21;
pub const VALUE_APPEND_SPEED: usize = 22;
pub const VALUE_APPEND_FIXUP: usize = 23;
pub const VALUE_APPEND_FAINT: usize = 24;
pub const VALUE_MOVE: usize = 28;
pub const VALUE_MAGIC_ATTACK: usize = 29;
pub const VALUE_MAGIC_DEFEND: usize = 30;

pub const TIMER_SPEED: usize = 0;
pub const TIMER_SPEED_TIME: usize = 1;
pub const TIMER_FIXUP: usize = 2;
pub const TIMER_FAINT: usize = 3;
pub const TIMER_HIDE: usize = 4;
pub const TIMER_FIND_HIDE: usize = 5;
pub const TIMER_IMMUNITY: usize = 6;
pub const TIMER_NO_EXPEND: usize = 7;
pub const TIMER_NEXT_COOL: usize = 8;
pub const TIMER_COOL: usize = 9;
pub const TIMER_IMMUNITY_WU: usize = 10;
pub const TIMER_LOWER_ATTACK: usize = 11;
pub const TIMER_LOWER_DEFEND: usize = 12;
pub const TIMER_LOWER_ACCURACY: usize = 13;
pub const TIMER_LOWER_DODGE: usize = 14;
pub const TIMER_SUCK: usize = 15;
pub const TIMER_RECOVER: usize = 16;
pub const TIMER_TURN_ATTACK_WU: usize = 17;
pub const TIMER_TURN_DEFEND_WU: usize = 18;
pub const TIMER_ACCURACY: usize = 19;
pub const TIMER_DODGE: usize = 20;
pub const TIMER_MAGIC_ATTACK: usize = 21;
pub const TIMER_MAGIC_DEFEND: usize = 22;

/// How long a player is safe from a new 减速 / 定身 after one ended.
pub const CONTROL_IMMUNITY_SECONDS: i32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectivePlayerStats {
    pub attack: DamageChannels,
    pub defence: DamageChannels,
    pub accuracy: i32,
    pub dodge: i32,
    pub life_max: i32,
    pub thew_max: i32,
    pub mana_max: i32,
    pub dander_max: i32,
    pub critical_bonus: i32,
    pub attack_element: WuXing,
    pub defend_element: WuXing,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EffectTickResult {
    pub life_added: i32,
    pub thew_added: i32,
    pub mana_added: i32,
    pub inventory_changed: bool,
    pub changed: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AppliedPlayerDamage {
    pub requested: i32,
    pub life_damage: i32,
    pub mana_damage: i32,
    pub thew_damage: i32,
    pub killed: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OnHitReaction {
    pub reflected_damage: i32,
    pub life_restored: i32,
    pub mana_restored: i32,
}

fn level_for<'a>(player: &PlayerState, template: &'a SkillTemplate) -> Option<&'a SkillLevel> {
    let learned = player.skills.iter().find(|skill| {
        skill.skill_id == template.id || (skill.skill_id.is_empty() && skill.name == template.name)
    })?;
    template
        .levels
        .get(usize::from(learned.level.checked_sub(1)?))
}

fn effect(level: &SkillLevel, key: &str) -> i32 {
    level.effects.get(key).copied().unwrap_or(0)
}

pub(crate) fn source_add_resource(current: i32, delta: i32, maximum: i32) -> i32 {
    // AddSpcLife/Thew/Mana returns immediately for a non-negative addition to
    // an already-full pool; otherwise it adds once and clamps both bounds.
    if current >= maximum && delta >= 0 {
        current
    } else {
        current.saturating_add(delta).clamp(0, maximum.max(0))
    }
}

#[cfg(test)]
pub(crate) fn apply_equipment_fetch(player: &mut PlayerState) {
    apply_equipment_fetch_with_maxima(player, [player.life_max, player.thew_max, player.mana_max]);
}

pub(crate) fn apply_equipment_fetch_with_maxima(player: &mut PlayerState, maxima: [i32; 3]) {
    player.life = source_add_resource(player.life, player.equipment_fetch[0], maxima[0]);
    player.thew = source_add_resource(player.thew, player.equipment_fetch[1], maxima[1]);
    player.mana = source_add_resource(player.mana, player.equipment_fetch[2], maxima[2]);
}

/// Rebuild the selected server's three `EFFECT_SIT_*` slots.
///
/// Every learned level-zero-function 心法 contributes its life/thew/mana
/// costs as meditation recovery; these values are benefits here, not casting
/// expenditures. The base stat fifths are the source `SpcOnTimer` rate, kept
/// for reference tests; live recovery uses [`sitting_recovery_rate`].
#[cfg(test)]
pub(crate) fn source_sitting_recovery(
    player: &PlayerState,
    catalogue: &SkillCatalogue,
) -> [i32; 3] {
    let bonus = heart_method_sitting_bonus(player, catalogue);
    [
        (player.body / 5).saturating_add(bonus[0]),
        (player.strength / 5).saturating_add(bonus[1]),
        (player.soul / 5).saturating_add(bonus[2]),
    ]
}

/// The learned level-zero-function 心法 recovery (`EFFECT_SIT_*`).
pub(crate) fn heart_method_sitting_bonus(
    player: &PlayerState,
    catalogue: &SkillCatalogue,
) -> [i32; 3] {
    let mut recovery = [0_i32; 3];
    for learned in &player.skills {
        let Some(template) = catalogue.template_for_entry(learned) else {
            continue;
        };
        if template.func != "0" {
            continue;
        }
        let Some(index) = learned.level.checked_sub(1) else {
            continue;
        };
        let Some(level) = template.levels.get(usize::from(index)) else {
            continue;
        };
        recovery[0] = recovery[0].saturating_add(level.costs.life);
        recovery[1] = recovery[1].saturating_add(level.costs.thew);
        recovery[2] = recovery[2].saturating_add(level.costs.mana);
    }
    recovery
}

/// Share of each maximum that one second of 打坐 restores (per mille).
/// Product decision: meditation heals by percentage, 2% per second (about
/// 50 seconds from empty to full) whatever the character's 体质, instead of
/// the source 体质/5; the learned 心法 bonus is still added on top.
pub(crate) const SIT_RECOVERY_PER_MILLE: i32 = 20;

/// Per-second 打坐 recovery: the percentage of each maximum plus the 心法 bonus.
pub(crate) fn sitting_recovery_rate(heart_method: [i32; 3], max: [i32; 3]) -> [i32; 3] {
    std::array::from_fn(|index| {
        let share = max[index].max(0).saturating_mul(SIT_RECOVERY_PER_MILLE) / 1000;
        share.max(1).saturating_add(heart_method[index])
    })
}

/// Exact `TMainForm::GetSkillEffect` behavior.
///
/// Positive values keep the greater value, a negative value reduces a
/// positive slot, and competing negative values keep the more negative one.
/// The source returns true for a positive value against an existing negative
/// slot without changing that slot; this unintuitive case is preserved.
pub fn merge_source_effect(current: &mut i32, incoming: i32) -> bool {
    if *current == 0 {
        *current = incoming;
    } else if incoming < 0 {
        if *current > 0 {
            *current += incoming;
            if *current < 0 {
                *current = 0;
            }
        } else if *current < 0 {
            if incoming < *current {
                *current = incoming;
            } else {
                return false;
            }
        }
    } else if *current > 0 {
        if incoming >= *current {
            *current = incoming;
        } else {
            return false;
        }
    }
    true
}

fn set_timed_value(
    effects: &mut RuntimeEffects,
    value_slot: usize,
    timer_slot: usize,
    incoming: i32,
    duration: i32,
) -> bool {
    if incoming == 0 {
        return false;
    }
    if merge_source_effect(&mut effects.values[value_slot], incoming) {
        effects.timers[timer_slot] = duration.max(0);
        true
    } else {
        false
    }
}

pub(crate) fn source_turn(element: WuXing) -> WuXing {
    match element {
        WuXing::Metal => WuXing::Fire,
        WuXing::Wood => WuXing::Metal,
        WuXing::Water => WuXing::Earth,
        WuXing::Fire => WuXing::Water,
        WuXing::Earth => WuXing::Wood,
        WuXing::Unspecified | WuXing::None => WuXing::None,
    }
}

/// Source `m_Cloth` of the wedding outfit (body 8 and above).
pub const SOURCE_WEDDING_CLOTH: u16 = 2048;
/// Source wedding-outfit walking speed.
pub const SOURCE_WEDDING_SPEED: u8 = 2;

/// Authoritative movement speed while a source speed state is active.
///
/// `SetSpcStateEffect` adds the signed modifier to `m_Speed`, then stores that
/// resulting speed in `m_StateEffect[EFFECT_SPEED]`. `GetSpcState` uses the
/// stored result until `EFFECT_SPEEDTIME` expires. Keep the durable/base
/// `PlayerState::speed` untouched so expiry and reconnect cannot accumulate
/// modifiers.
///
/// `GetSpcState` then forces speed 2 while the wedding outfit is worn
/// (`if (m_Cloth >= 2048) m_Speed = 2`, GameServer GameMain.cpp:5480-5482),
/// after every speed buff and mount.
pub fn effective_player_speed(player: &PlayerState) -> u8 {
    if player.cloth_appearance >= SOURCE_WEDDING_CLOTH {
        return SOURCE_WEDDING_SPEED;
    }
    let base =
        if player.effects.timers[TIMER_SPEED_TIME] > 0 && player.effects.timers[TIMER_SPEED] > 0 {
            player.effects.timers[TIMER_SPEED]
                .clamp(1, i32::from(crate::movement::SOURCE_MAX_SPEED)) as u8
        } else {
            player.speed.clamp(1, crate::movement::SOURCE_MAX_SPEED)
        };
    let faster = player.title_bonuses.move_speed_pct + player.perks.move_speed_pct;
    let steps = &crate::v3_config::current().equipment_rules.perk_caps;
    let steps = steps.move_speed_steps_pct.iter();
    base.saturating_add(steps.filter(|step| faster >= **step).count() as u8)
        .min(crate::movement::SOURCE_MAX_SPEED)
}

fn activate_player_speed(player: &mut PlayerState, modifier: i32, duration: i32) -> bool {
    if player.effects.timers[TIMER_SPEED] != 0 || modifier == 0 {
        return false;
    }
    player.effects.timers[TIMER_SPEED] =
        (i32::from(player.speed) + modifier).clamp(1, i32::from(crate::movement::SOURCE_MAX_SPEED));
    if player.effects.timers[TIMER_SPEED_TIME] == 0 && duration > 0 {
        player.effects.timers[TIMER_SPEED_TIME] = duration;
    }
    true
}

/// Reset a caster-owned `KsSkill::m_LastTimer` while preserving the first
/// `KmUseSkillList::AddTail` position used by the Windows status strip.
pub(crate) fn activate_owned_skill(
    effects: &mut RuntimeEffects,
    skill_id: &str,
    duration: i32,
) -> bool {
    let skill_id = skill_id.to_string();
    if !effects.active_skills.contains_key(&skill_id) {
        effects.active_skill_order.push(skill_id.clone());
    }
    effects.active_skills.insert(skill_id, duration.max(0)) != Some(duration.max(0))
}

/// `RecvSpcMagic` loads the caster's `m_LastTimer = m_Last` when the cast is
/// accepted (GameMain.cpp:1911-1912), and `SpcOnTimer` counts it down through
/// the `施法时间` ready phase. A buff released after its ready delay therefore
/// has only `m_Last - m_Ready` seconds left. Age the owned entry that this
/// release just (re)loaded with its full duration.
pub(crate) fn age_owned_skill_from_cast_start(
    effects: &mut RuntimeEffects,
    skill_id: &str,
    full_duration: i32,
    cast_delay_secs: i32,
) -> bool {
    match effects.active_skills.get_mut(skill_id) {
        Some(remaining) if cast_delay_secs > 0 && *remaining == full_duration.max(0) => {
            *remaining = (full_duration - cast_delay_secs).max(0);
            true
        }
        _ => false,
    }
}

/// Reproduce `KmMenu::NewBeSkill`: a first identity is appended, while an
/// equal/higher incoming level reloads the icon definition and resets its
/// source duration without changing list position. A lower level is ignored.
pub(crate) fn record_received_skill(
    effects: &mut RuntimeEffects,
    skill_id: &str,
    level: u8,
    duration: i32,
) -> bool {
    let duration = duration.max(0);
    if let Some(current) = effects.received_skills.get_mut(skill_id) {
        if level < current.level {
            return false;
        }
        let changed = current.level != level || current.remaining_seconds != duration;
        current.level = level;
        current.remaining_seconds = duration;
        return changed;
    }
    let skill_id = skill_id.to_string();
    effects.received_skill_order.push(skill_id.clone());
    effects.received_skills.insert(
        skill_id,
        xlqy3_shared::models::ReceivedSkillStatus {
            level,
            remaining_seconds: duration,
        },
    );
    true
}

pub fn effective_player_stats(
    player: &PlayerState,
    catalogue: &SkillCatalogue,
) -> EffectivePlayerStats {
    let mut result = EffectivePlayerStats {
        attack: DamageChannels {
            physical: player.phys_atk,
            magical: player.magic_atk,
            fire: player.fire_atk,
            lightning: player.lightning_atk,
            ice: player.ice_atk,
            poison: player.poison_atk,
        },
        defence: DamageChannels {
            physical: player.phys_def,
            magical: player.magic_def,
            fire: player.fire_def,
            lightning: player.lightning_def,
            ice: player.ice_def,
            poison: player.poison_def,
        },
        accuracy: player.accuracy,
        dodge: player.dodge,
        life_max: player.life_max,
        thew_max: player.thew_max,
        mana_max: player.mana_max,
        dander_max: player.dander_max,
        critical_bonus: player.effects.values[VALUE_SUPER],
        attack_element: player.wu_xing_atk,
        defend_element: player.wu_xing_def,
    };

    // The equipment/base checkpoint already contains the durable flag
    // multipliers. Source GetSpcState applies those multipliers only after
    // skills and shared effect slots, so recover the exact pre-flag primary
    // totals before adding runtime skill state, then reapply them below.
    let double_attack = crate::source_flags::active(player, crate::source_flags::DOUBLE_ATTACK);
    let double_defence = crate::source_flags::active(player, crate::source_flags::DOUBLE_DEFENCE);
    let double_life = crate::source_flags::active(player, crate::source_flags::DOUBLE_LIFE);
    if double_attack {
        result.attack.physical /= 2;
        result.attack.magical /= 2;
    }
    if double_defence {
        result.defence.physical /= 2;
        result.defence.magical /= 2;
    }
    if double_life {
        result.life_max /= 2;
    }

    // GetSpcState walks learned skills in list order. Every BASIC skill and
    // every active ENHANCE contributes its channels/resources. Resolve this
    // from the equipment-derived base on every read so upgrades, equipment
    // rebuilds, death cleanup, map movement, and reconnect cannot feed a
    // prior derived total into the next pass.
    for learned in &player.skills {
        let Some(template) = catalogue.template_for_entry(learned) else {
            continue;
        };
        let contributes = match source_skill_function(template) {
            Some(SourceSkillFunction::Passive) => true,
            Some(SourceSkillFunction::Enhance) => {
                player.effects.active_skills.contains_key(&template.id)
            }
            _ => false,
        };
        if !contributes {
            continue;
        }
        let Some(index) = learned.level.checked_sub(1) else {
            continue;
        };
        let Some(level) = template.levels.get(usize::from(index)) else {
            continue;
        };
        if let Some(attack) = &level.attack {
            result.attack.physical += attack.phys;
            result.attack.magical += attack.magic;
            result.attack.fire += attack.fire;
            result.attack.lightning += attack.lightning;
            result.attack.ice += attack.ice;
            // The selected GetSpcState implementation explicitly applies
            // active-skill channels 0..4 and omits index 5 (poison).
        }
        if let Some(defend) = &level.defend {
            result.defence.physical += defend.phys;
            result.defence.magical += defend.magic;
            result.defence.fire += defend.fire;
            result.defence.lightning += defend.lightning;
            result.defence.ice += defend.ice;
            // As above, active-skill poison defence is omitted by the source.
        }
        result.accuracy += level.stat_bonus.bonus_accuracy;
        result.dodge += level.stat_bonus.bonus_dodge;
        result.life_max += level.stat_bonus.bonus_life;
        result.thew_max += level.stat_bonus.bonus_thew;
        result.mana_max += level.stat_bonus.bonus_mana;
        // The source derives maximum rage from the complete pre-flag life
        // maximum. DOUBLE_LIFE changes life only, not rage.
        result.dander_max += level.stat_bonus.bonus_life;
        // Deliberate fix of a source bug: GetSpcState (GameMain.cpp:5314)
        // writes `m_Effect[EFFECT_SUPER] = Skill->m_Effect[FUNC_SUPER]` for
        // every contributing skill, so any later BASIC skill without 会心
        // (灵水诀, 本命真源, the 禅宗 passives, ...) reset the 会心 passives
        // 圣地诀 / 梵圣真意 / 大衍天雷 to zero. Every other channel in that
        // loop sums; 会心 sums here too.
        result.critical_bonus += effect(level, "super");
        if matches!(
            source_skill_function(template),
            Some(SourceSkillFunction::Passive)
        ) {
            // A BASIC skill's 命中率/闪避率 (菩提一气) was loaded but never read
            // by the source. Active ENHANCE/LOWER rows reach the same stat
            // through the timed VALUE_ACCURACY/VALUE_DODGE slots below, so a
            // permanent passive adds its row value directly.
            result.accuracy += effect(level, "accuracy");
            result.dodge += effect(level, "dodge");
        }
    }

    result.attack.physical += player.effects.values[VALUE_LOWER_ATTACK];
    result.attack.magical += player.effects.values[VALUE_MAGIC_ATTACK];
    result.defence.physical += player.effects.values[VALUE_LOWER_DEFEND];
    result.defence.magical += player.effects.values[VALUE_MAGIC_DEFEND];
    result.accuracy += player.effects.values[VALUE_LOWER_ACCURACY];
    result.dodge += player.effects.values[VALUE_LOWER_DODGE];
    result.accuracy += player.effects.values[VALUE_ACCURACY];
    result.dodge += player.effects.values[VALUE_DODGE];

    if double_attack {
        result.attack.physical = result.attack.physical.saturating_mul(2);
        result.attack.magical = result.attack.magical.saturating_mul(2);
    }
    if double_defence {
        result.defence.physical = result.defence.physical.saturating_mul(2);
        result.defence.magical = result.defence.magical.saturating_mul(2);
    }
    if double_life {
        result.life_max = result.life_max.saturating_mul(2);
    }

    // 3.0: the capped bonuses of collected titles (independent of the worn
    // one) and the attributes of worn equipment.
    let tb = &player.title_bonuses;
    let perks = &player.perks;
    let attack_pct = tb.attack_pct.max(0.0) + perks.attack_pct;
    let defense_pct = tb.defense_pct.max(0.0) + perks.defense_pct;
    let hp_pct = tb.hp_pct.max(0.0) + perks.max_hp_pct;
    if tb.flat_attack != 0 || attack_pct > 0.0 {
        let mult = 1.0 + attack_pct / 100.0;
        result.attack.physical =
            ((result.attack.physical.saturating_add(tb.flat_attack)) as f64 * mult).round() as i32;
        result.attack.magical =
            ((result.attack.magical.saturating_add(tb.flat_attack)) as f64 * mult).round() as i32;
    }
    if tb.flat_defense != 0 || defense_pct > 0.0 {
        let mult = 1.0 + defense_pct / 100.0;
        result.defence.physical = ((result.defence.physical.saturating_add(tb.flat_defense)) as f64
            * mult)
            .round() as i32;
        result.defence.magical =
            ((result.defence.magical.saturating_add(tb.flat_defense)) as f64 * mult).round() as i32;
    }
    if tb.flat_hp != 0 || hp_pct > 0.0 {
        let mult = 1.0 + hp_pct / 100.0;
        result.life_max =
            ((result.life_max.saturating_add(tb.flat_hp)) as f64 * mult).round() as i32;
    }
    add_elemental_perks(&mut result, perks);
    result.critical_bonus += perks.crit_pct.round() as i32;

    for value in [
        &mut result.attack.physical,
        &mut result.attack.magical,
        &mut result.attack.fire,
        &mut result.attack.lightning,
        &mut result.attack.ice,
        &mut result.attack.poison,
        &mut result.defence.physical,
        &mut result.defence.magical,
        &mut result.defence.fire,
        &mut result.defence.lightning,
        &mut result.defence.ice,
        &mut result.defence.poison,
        &mut result.accuracy,
        &mut result.dodge,
        &mut result.life_max,
        &mut result.thew_max,
        &mut result.mana_max,
        &mut result.dander_max,
    ] {
        *value = (*value).max(0);
    }
    if player.effects.timers[TIMER_TURN_ATTACK_WU] > 0 {
        result.attack_element = source_turn(result.attack_element);
    }
    if player.effects.timers[TIMER_TURN_DEFEND_WU] > 0 {
        result.defend_element = source_turn(result.defend_element);
    }
    result
}

/// 五行攻击 strengthens the element the character is strongest in, 五行防御
/// all four; the percentages then count for every one.
fn add_elemental_perks(stats: &mut EffectivePlayerStats, perks: &xlqy3_shared::v3::perks::Perks) {
    let elements = |channels: &mut DamageChannels, change: &dyn Fn(usize, i32) -> f64| {
        let all = [
            &mut channels.fire,
            &mut channels.lightning,
            &mut channels.ice,
            &mut channels.poison,
        ];
        for (index, value) in all.into_iter().enumerate() {
            *value = change(index, *value).round() as i32;
        }
    };
    let attack = &mut stats.attack;
    let by_element = [attack.fire, attack.lightning, attack.ice, attack.poison];
    let best = (0..4).rev().max_by_key(|index| by_element[*index]);
    elements(attack, &|index, value| {
        let flat = if Some(index) == best {
            perks.wuxing_atk
        } else {
            0.0
        };
        (f64::from(value) + flat) * (1.0 + perks.wuxing_atk_pct / 100.0)
    });
    elements(&mut stats.defence, &|_, value| {
        (f64::from(value) + perks.wuxing_def) * (1.0 + perks.wuxing_def_pct / 100.0)
    });
}

/// Restore the three source pools after a level transition. Call this only
/// after equipment-derived maxima have been recalculated, so the visible
/// current values match the same effective maxima published to the client.
pub fn refill_player_resources_to_effective_max(
    player: &mut PlayerState,
    catalogue: &SkillCatalogue,
) -> EffectivePlayerStats {
    let stats = effective_player_stats(player, catalogue);
    player.life = stats.life_max;
    player.thew = stats.thew_max;
    player.mana = stats.mana_max;
    stats
}

/// Apply the final source `GetSpcState` resource clamps after equipment,
/// learned passives, and transient effects have all contributed their maxima.
/// Keeping this outside the equipment-only rebuild prevents an equip change
/// from discarding resources that are still valid under an active skill.
pub fn clamp_player_resources(player: &mut PlayerState, catalogue: &SkillCatalogue) {
    let stats = effective_player_stats(player, catalogue);
    player.life = player.life.clamp(0, stats.life_max);
    player.thew = player.thew.clamp(0, stats.thew_max);
    player.mana = player.mana.clamp(0, stats.mana_max);
    player.dander = player.dander.clamp(0, stats.dander_max);
}

fn crowd_control_immune(
    player: &PlayerState,
    catalogue: &SkillCatalogue,
    effect_name: &str,
) -> bool {
    player
        .effects
        .active_skills
        .iter()
        .any(|(skill_id, remaining)| {
            *remaining > 0
                && catalogue
                    .get_by_id(skill_id)
                    .filter(|template| template.func == "5")
                    .and_then(|template| level_for(player, template))
                    .is_some_and(|level| effect(level, effect_name) > 0)
        })
}

fn apply_attack_statuses(
    player: &mut PlayerState,
    catalogue: &SkillCatalogue,
    level: &SkillLevel,
) -> StatusOutcome {
    let mut outcome = StatusOutcome::default();
    let speed = effect(level, "speed");
    if player.effects.timers[TIMER_SPEED] == 0
        && player.effects.slow_immunity == 0
        && speed < 0
        && !crowd_control_immune(player, catalogue, "speed")
        && activate_player_speed(player, speed, i32::from(level.timing.duration))
    {
        outcome.land();
    }
    let fixup = effect(level, "fixup");
    if player.effects.timers[TIMER_FIXUP] == 0
        && player.effects.root_immunity == 0
        && fixup > 0
        && !crowd_control_immune(player, catalogue, "fixup")
    {
        player.effects.timers[TIMER_FIXUP] = fixup;
        outcome.land();
    }
    // SetSpcStateEffect clears a player's previous faint before applying the
    // incoming attack/lower skill, even when this level has no faint value.
    outcome.changed |= player.effects.timers[TIMER_FAINT] != 0;
    player.effects.timers[TIMER_FAINT] = 0;
    let faint = effect(level, "faint");
    if faint > 0 && !crowd_control_immune(player, catalogue, "faint") {
        player.effects.timers[TIMER_FAINT] = faint;
        outcome.land();
    }
    outcome
}

/// Apply a self/player-side non-damage skill at its already validated level.
pub fn apply_player_skill(
    player: &mut PlayerState,
    catalogue: &SkillCatalogue,
    template: &SkillTemplate,
    level: &SkillLevel,
) -> bool {
    apply_player_skill_inner(player, catalogue, template, level, false).changed
}

/// Apply the selected server's `IsBeMagic` player-recipient branch.
///
/// An incoming ENHANCE does not make a skill in the recipient's learned list
/// active. Instead, its positive physical/magical attack and defence values
/// enter the shared timed effect slots, while the common accuracy, movement,
/// shield, recovery, and element branches still apply to that recipient.
///
/// The icon of an ATTACK/LOWER skill shows what it left on the player: when
/// all of its statuses were refused (one is in force, or the player is immune
/// after it), the icon list stays as it is. See [`received`].
pub fn apply_incoming_player_skill(
    player: &mut PlayerState,
    catalogue: &SkillCatalogue,
    template: &SkillTemplate,
    level: &SkillLevel,
    learned_level: u8,
) -> bool {
    let outcome = apply_player_skill_inner(player, catalogue, template, level, true);
    if !outcome.landed && received::carries_status(template, level) {
        return outcome.changed;
    }
    outcome.changed
        | record_received_skill(
            &mut player.effects,
            &template.id,
            learned_level,
            i32::from(level.timing.duration),
        )
}

/// Apply a monster's ATTACK/LOWER magic that reached the player.
///
/// `RecvSpcBeMagic` / `CheckSpcHurt` load the NPC skill at
/// `Npc->m_MagicLevel` and call `SetSpcStateEffect(Spc, Skill, FALSE)`; the
/// `FALSE` owner flag makes it an `IsBeMagic` application, which both applies
/// the slow/fix/faint and lower slots and sends `NM_SPC_BEMAGICEFFECT` so the
/// recipient's `m_BeSkillList` shows the monster skill's icon and duration.
pub fn apply_npc_skill_to_player(
    player: &mut PlayerState,
    catalogue: &SkillCatalogue,
    template: &SkillTemplate,
    level: &SkillLevel,
    magic_level: u8,
) -> bool {
    if !matches!(template.func.as_str(), "3" | "6") {
        return false;
    }
    apply_incoming_player_skill(player, catalogue, template, level, magic_level)
}

fn apply_player_skill_inner(
    player: &mut PlayerState,
    catalogue: &SkillCatalogue,
    template: &SkillTemplate,
    level: &SkillLevel,
    incoming: bool,
) -> StatusOutcome {
    let duration = i32::from(level.timing.duration);
    let mut changed = false;
    let mut landed = true;
    match template.func.as_str() {
        "1" => {
            if incoming {
                let attack = level.attack.clone().unwrap_or_default();
                let defend = level.defend.clone().unwrap_or_default();
                for (value, value_slot, timer_slot) in [
                    (attack.phys, VALUE_LOWER_ATTACK, TIMER_LOWER_ATTACK),
                    (defend.phys, VALUE_LOWER_DEFEND, TIMER_LOWER_DEFEND),
                    (attack.magic, VALUE_MAGIC_ATTACK, TIMER_MAGIC_ATTACK),
                    (defend.magic, VALUE_MAGIC_DEFEND, TIMER_MAGIC_DEFEND),
                ] {
                    if value > 0 {
                        changed |= set_timed_value(
                            &mut player.effects,
                            value_slot,
                            timer_slot,
                            value,
                            duration,
                        );
                    }
                }
            } else {
                changed |= activate_owned_skill(&mut player.effects, &template.id, duration);
            }
            let accuracy = effect(level, "accuracy");
            changed |= set_timed_value(
                &mut player.effects,
                VALUE_ACCURACY,
                TIMER_ACCURACY,
                accuracy,
                duration,
            );
            let dodge = effect(level, "dodge");
            changed |= set_timed_value(
                &mut player.effects,
                VALUE_DODGE,
                TIMER_DODGE,
                dodge,
                duration,
            );
            let speed = effect(level, "speed");
            if speed > 0 {
                changed |= activate_player_speed(player, speed, duration);
            }
            // ENHANCE can carry negative values intended to shorten an
            // existing slow/fix through GetSkillEffect. The speed condition
            // is normally false because the state slot stores resulting
            // speed, but retaining it preserves the selected branch exactly.
            if speed < 0 && player.effects.timers[TIMER_SPEED] < 0 {
                changed |= merge_source_effect(&mut player.effects.timers[TIMER_SPEED_TIME], speed);
            }
            let fixup = effect(level, "fixup");
            if fixup < 0 {
                changed |= merge_source_effect(&mut player.effects.timers[TIMER_FIXUP], fixup);
            }
            if effect(level, "hide") > 0 {
                changed |= merge_source_effect(
                    &mut player.effects.timers[TIMER_HIDE],
                    effect(level, "hide"),
                );
            }
            if effect(level, "cool") > 0 {
                for learned in &mut player.skills {
                    learned.cooldown_ticks = 0;
                }
                // GameMain.cpp:2284 then puts the casting skill itself back on
                // its full interval. An incoming cast's skill object belongs
                // to the caster, so only a self cast re-arms a learned entry.
                if !incoming {
                    if let Some(own) = player.skills.iter_mut().find(|learned| {
                        learned.skill_id == template.id
                            || (learned.skill_id.is_empty() && learned.name == template.name)
                    }) {
                        own.cooldown_ticks = player.perks.cooldown(level.timing.cooldown);
                    }
                }
                player.effects.timers[TIMER_COOL] = effect(level, "cool");
                changed = true;
            }
            if effect(level, "next_cool") > 0 {
                changed |= merge_source_effect(
                    &mut player.effects.timers[TIMER_NEXT_COOL],
                    effect(level, "next_cool"),
                );
            }
            if effect(level, "find_hide") > 0 {
                changed |= merge_source_effect(
                    &mut player.effects.timers[TIMER_FIND_HIDE],
                    effect(level, "find_hide"),
                );
            }
            let shield = effect(level, "suck");
            if player.effects.values[VALUE_SUCK] == 0 && shield > 0 {
                changed |= set_timed_value(
                    &mut player.effects,
                    VALUE_SUCK,
                    TIMER_SUCK,
                    shield,
                    duration,
                );
            }
            for (key, slot) in [
                ("attack_wu", VALUE_ATTACK_WU),
                ("defend_wu", VALUE_DEFEND_WU),
                ("mana_life", VALUE_MANA_LIFE),
                ("thew_life", VALUE_THEW_LIFE),
            ] {
                let incoming = effect(level, key);
                if incoming > 0 {
                    changed |= merge_source_effect(&mut player.effects.values[slot], incoming);
                }
            }
            if effect(level, "no_expend") > 0 {
                changed |= merge_source_effect(
                    &mut player.effects.timers[TIMER_NO_EXPEND],
                    effect(level, "no_expend"),
                );
            }
        }
        "2" => {
            // KmNpc.cpp:875-879: the caster's client lists any untargeted
            // non-ATTACK/LOWER skill in m_UseSkillList for `m_Last` seconds.
            if !incoming && duration > 0 {
                changed |= activate_owned_skill(&mut player.effects, &template.id, duration);
            }
            if effect(level, "unchain") > 0 {
                clear_negative_effects(player);
                changed = true;
            }
            // `FUNC_TRANS_LIFE` applies `Skill->m_Life` immediately to the
            // player selected by SetSpcStateEffect. Caster-side life cost is a
            // separate SKILL-004 concern; this recipient primitive owns the
            // source AddSpcLife operation and its cap.
            if effect(level, "trans_life") > 0 && level.stat_bonus.bonus_life != 0 {
                let before = player.life;
                let maximum = effective_player_stats(player, catalogue).life_max;
                player.life =
                    source_add_resource(player.life, level.stat_bonus.bonus_life, maximum);
                changed |= player.life != before;
            }
            if duration > 0 {
                player.effects.timers[TIMER_RECOVER] = duration;
                player.effects.values[VALUE_RECOVER_LIFE] = level.stat_bonus.bonus_life;
                player.effects.values[VALUE_RECOVER_THEW] = level.stat_bonus.bonus_thew;
                player.effects.values[VALUE_RECOVER_MANA] = level.stat_bonus.bonus_mana;
                changed = true;
            }
        }
        "4" => {
            if !incoming {
                changed |= activate_owned_skill(&mut player.effects, &template.id, duration);
            }
            let attack = level.attack.clone().unwrap_or_default();
            for (incoming, slot) in [
                (attack.phys, VALUE_REBOUND_ATTACK),
                (attack.magic, VALUE_REBOUND_MAGIC),
                (level.stat_bonus.bonus_life, VALUE_SUCK_LIFE),
                (level.stat_bonus.bonus_mana, VALUE_SUCK_MANA),
            ] {
                if incoming > 0 {
                    changed |= merge_source_effect(&mut player.effects.values[slot], incoming);
                }
            }
        }
        "5" => {
            if !incoming {
                changed |= activate_owned_skill(&mut player.effects, &template.id, duration);
            }
            let attack = level.attack.clone().unwrap_or_default();
            if attack.phys > 0 {
                changed |=
                    merge_source_effect(&mut player.effects.timers[TIMER_IMMUNITY], duration);
            }
            if !matches!(template.wu_xing.as_str(), "" | "NONE") {
                changed |=
                    merge_source_effect(&mut player.effects.timers[TIMER_IMMUNITY_WU], duration);
            }
        }
        "8" => {
            if !incoming {
                changed |= activate_owned_skill(&mut player.effects, &template.id, duration);
            }
            if effect(level, "attack_wu") > 0 {
                changed |=
                    merge_source_effect(&mut player.effects.timers[TIMER_TURN_ATTACK_WU], duration);
            }
            if effect(level, "defend_wu") > 0 {
                changed |=
                    merge_source_effect(&mut player.effects.timers[TIMER_TURN_DEFEND_WU], duration);
            }
        }
        "9" => {
            if !incoming {
                changed |= activate_owned_skill(&mut player.effects, &template.id, duration);
            }
            for (key, slot) in [
                ("speed", VALUE_APPEND_SPEED),
                ("fixup", VALUE_APPEND_FIXUP),
                ("faint", VALUE_APPEND_FAINT),
            ] {
                let incoming = effect(level, key);
                if incoming > 0 {
                    changed |= merge_source_effect(&mut player.effects.values[slot], incoming);
                }
            }
        }
        "3" | "6" => {
            let statuses = apply_attack_statuses(player, catalogue, level);
            changed |= statuses.changed;
            landed = statuses.landed;
            if template.func == "6" {
                if !incoming && template.damage_cap == 0 && template.target == "SELF_OR_CASTER_AREA"
                {
                    changed |= activate_owned_skill(&mut player.effects, &template.id, duration);
                    changed |= apply_self_lower_values(&mut player.effects, level, duration);
                } else {
                    let lowered = apply_lower_values(&mut player.effects, level, duration);
                    changed |= lowered;
                    landed |= lowered;
                }
            }
        }
        _ => {}
    }
    StatusOutcome { changed, landed }
}

fn apply_self_lower_values(
    effects: &mut RuntimeEffects,
    level: &SkillLevel,
    duration: i32,
) -> bool {
    let attack = level.attack.clone().unwrap_or_default();
    let defend = level.defend.clone().unwrap_or_default();
    let mut changed = false;
    for (incoming, value_slot, timer_slot) in [
        (attack.phys, VALUE_LOWER_ATTACK, TIMER_LOWER_ATTACK),
        (defend.phys, VALUE_LOWER_DEFEND, TIMER_LOWER_DEFEND),
        (attack.magic, VALUE_MAGIC_ATTACK, TIMER_MAGIC_ATTACK),
        (defend.magic, VALUE_MAGIC_DEFEND, TIMER_MAGIC_DEFEND),
        (
            level.stat_bonus.bonus_accuracy,
            VALUE_LOWER_ACCURACY,
            TIMER_LOWER_ACCURACY,
        ),
        (
            level.stat_bonus.bonus_dodge,
            VALUE_LOWER_DODGE,
            TIMER_LOWER_DODGE,
        ),
        (effect(level, "accuracy"), VALUE_ACCURACY, TIMER_ACCURACY),
        (effect(level, "dodge"), VALUE_DODGE, TIMER_DODGE),
    ] {
        if incoming != 0 {
            changed |= set_timed_value(effects, value_slot, timer_slot, incoming, duration);
        }
    }
    changed
}

fn apply_lower_values(effects: &mut RuntimeEffects, level: &SkillLevel, duration: i32) -> bool {
    let attack = level.attack.clone().unwrap_or_default();
    let defend = level.defend.clone().unwrap_or_default();
    let mut changed = false;
    for (incoming, value_slot, timer_slot) in [
        (attack.phys, VALUE_LOWER_ATTACK, TIMER_LOWER_ATTACK),
        (defend.phys, VALUE_LOWER_DEFEND, TIMER_LOWER_DEFEND),
        (attack.magic, VALUE_MAGIC_ATTACK, TIMER_MAGIC_ATTACK),
        (defend.magic, VALUE_MAGIC_DEFEND, TIMER_MAGIC_DEFEND),
        (
            level.stat_bonus.bonus_accuracy,
            VALUE_LOWER_ACCURACY,
            TIMER_LOWER_ACCURACY,
        ),
        (
            level.stat_bonus.bonus_dodge,
            VALUE_LOWER_DODGE,
            TIMER_LOWER_DODGE,
        ),
        (effect(level, "accuracy"), VALUE_ACCURACY, TIMER_ACCURACY),
        (effect(level, "dodge"), VALUE_DODGE, TIMER_DODGE),
    ] {
        if incoming < 0 {
            changed |= set_timed_value(effects, value_slot, timer_slot, incoming, duration);
        }
    }
    changed
}

fn apply_npc_lower_values(effects: &mut RuntimeEffects, level: &SkillLevel, duration: i32) -> bool {
    // SetNpcStateEffect handles only physical attack/defence, base
    // accuracy/dodge, and percentage accuracy/dodge. Unlike the player branch
    // it has no magical attack/defence cases.
    let timer = (duration / 10 + 1) * 10;
    let attack = level.attack.clone().unwrap_or_default();
    let defend = level.defend.clone().unwrap_or_default();
    let mut changed = false;
    for (incoming, value_slot, timer_slot) in [
        (attack.phys, VALUE_LOWER_ATTACK, TIMER_LOWER_ATTACK),
        (defend.phys, VALUE_LOWER_DEFEND, TIMER_LOWER_DEFEND),
        (
            level.stat_bonus.bonus_accuracy,
            VALUE_LOWER_ACCURACY,
            TIMER_LOWER_ACCURACY,
        ),
        (
            level.stat_bonus.bonus_dodge,
            VALUE_LOWER_DODGE,
            TIMER_LOWER_DODGE,
        ),
        (effect(level, "accuracy"), VALUE_ACCURACY, TIMER_ACCURACY),
        (effect(level, "dodge"), VALUE_DODGE, TIMER_DODGE),
    ] {
        if incoming < 0 {
            changed |= set_timed_value(effects, value_slot, timer_slot, incoming, timer);
        }
    }
    changed
}

/// Apply attack/lower status slots to a source NPC instance.
pub fn apply_npc_skill(
    npc: &mut NpcInstance,
    template: &SkillTemplate,
    level: &SkillLevel,
) -> bool {
    let mut changed = false;
    if matches!(template.func.as_str(), "3" | "6") {
        let speed = effect(level, "speed");
        if npc.effects.timers[TIMER_SPEED] == 0
            && speed < 0
            && npc.effects.values[VALUE_APPEND_SPEED] == 0
        {
            npc.effects.timers[TIMER_SPEED] = speed;
            if npc.effects.timers[TIMER_SPEED_TIME] == 0 && level.timing.duration > 0 {
                npc.effects.timers[TIMER_SPEED_TIME] = i32::from(level.timing.duration);
            }
            changed = true;
        }
        let fixup = effect(level, "fixup");
        if npc.effects.timers[TIMER_FIXUP] == 0
            && fixup > 0
            && npc.effects.values[VALUE_APPEND_FIXUP] == 0
        {
            npc.effects.timers[TIMER_FIXUP] = fixup;
            changed = true;
        }
        let faint = effect(level, "faint");
        if npc.effects.timers[TIMER_FAINT] == 0
            && faint > 0
            && npc.effects.values[VALUE_APPEND_FAINT] == 0
        {
            npc.effects.timers[TIMER_FAINT] = faint;
            changed = true;
        }
    }
    if template.func == "6" {
        changed |=
            apply_npc_lower_values(&mut npc.effects, level, i32::from(level.timing.duration));
    }
    changed
}

/// Set the speed without timed effects, for example when the player gets off
/// the mount. A 减速 in force goes on taking off as many points as before.
pub(crate) fn set_own_speed(player: &mut PlayerState, speed: u8) {
    if slowed(player) {
        let less = i32::from(player.speed) - player.effects.timers[TIMER_SPEED];
        player.effects.timers[TIMER_SPEED] = (i32::from(speed) - less).max(1);
    }
    player.speed = speed;
}

/// Whether a 减速 (not a 加速, which shares the slot) is in force.
pub(crate) fn slowed(player: &PlayerState) -> bool {
    player.effects.timers[TIMER_SPEED_TIME] > 0
        && (1..=i32::from(player.speed)).contains(&player.effects.timers[TIMER_SPEED])
}

/// A player whose 减速 or 定身 just ended cannot receive another one for
/// [`CONTROL_IMMUNITY_SECONDS`]. The source has no such pause: its slots only
/// refuse a second effect while the first one lasts, so a pack of monsters
/// reapplies it on the next hit and holds a player for good. Owner decision
/// 2026-12-16; from two seconds to four on 2026-12-28.
fn grant_control_immunity(player: &mut PlayerState, was_slowed: bool, was_rooted: bool) {
    if was_slowed && player.effects.timers[TIMER_SPEED_TIME] == 0 {
        player.effects.slow_immunity = CONTROL_IMMUNITY_SECONDS;
    }
    if was_rooted && player.effects.timers[TIMER_FIXUP] == 0 {
        player.effects.root_immunity = CONTROL_IMMUNITY_SECONDS;
    }
}

pub fn clear_negative_effects(player: &mut PlayerState) {
    let was_slowed = slowed(player);
    let was_rooted = player.effects.timers[TIMER_FIXUP] > 0;
    // FUNC_UNCHAIN clears client timers 1..22 except the shield lifetime.
    for timer in 1..player.effects.timers.len() {
        if timer != TIMER_SUCK {
            player.effects.timers[timer] = 0;
        }
    }
    grant_control_immunity(player, was_slowed, was_rooted);
    for slot in [
        VALUE_LOWER_ATTACK,
        VALUE_LOWER_DEFEND,
        VALUE_MAGIC_ATTACK,
        VALUE_MAGIC_DEFEND,
        VALUE_LOWER_ACCURACY,
        VALUE_LOWER_DODGE,
    ] {
        player.effects.values[slot] = 0;
    }
    if player.effects.values[VALUE_ACCURACY] < 0 {
        player.effects.values[VALUE_ACCURACY] = 0;
    }
    if player.effects.values[VALUE_DODGE] < 0 {
        player.effects.values[VALUE_DODGE] = 0;
    }
}

/// `SendSpcDie` cleanup. Active beneficial skill timers remain frozen while
/// dead in `SpcOnTimer`; reconnect is a separate full transient reset.
pub fn clear_player_effects_on_death(player: &mut PlayerState) {
    for timer in 1..player.effects.timers.len() {
        player.effects.timers[timer] = 0;
    }
    player.effects.timers[TIMER_SPEED] = 0;
    for slot in [
        VALUE_LOWER_ATTACK,
        VALUE_LOWER_DEFEND,
        VALUE_MAGIC_ATTACK,
        VALUE_MAGIC_DEFEND,
        VALUE_LOWER_ACCURACY,
        VALUE_LOWER_DODGE,
        VALUE_ACCURACY,
        VALUE_DODGE,
    ] {
        player.effects.values[slot] = 0;
    }
}

pub fn clear_transient_effects(player: &mut PlayerState) {
    player.effects = RuntimeEffects::default();
}

/// `ResetSpcFightPoint` clears exactly `m_StateEffect[0..23]` and
/// `m_Effect[0..31]`.  The per-skill `m_LastTimer`, item cooldown, and food
/// recovery accumulators are separate source fields and must survive.
pub(crate) fn clear_fight_reset_effect_arrays(player: &mut PlayerState) -> bool {
    let changed = player.effects.values.iter().any(|value| *value != 0)
        || player.effects.timers.iter().any(|value| *value != 0);
    player.effects.values.fill(0);
    player.effects.timers.fill(0);
    changed
}

fn clear_expired_value_slots(effects: &mut RuntimeEffects, expired: &[bool; 23]) {
    for (timer, value) in [
        (TIMER_LOWER_ATTACK, VALUE_LOWER_ATTACK),
        (TIMER_LOWER_DEFEND, VALUE_LOWER_DEFEND),
        (TIMER_LOWER_ACCURACY, VALUE_LOWER_ACCURACY),
        (TIMER_LOWER_DODGE, VALUE_LOWER_DODGE),
        (TIMER_SUCK, VALUE_SUCK),
        (TIMER_ACCURACY, VALUE_ACCURACY),
        (TIMER_DODGE, VALUE_DODGE),
        (TIMER_MAGIC_ATTACK, VALUE_MAGIC_ATTACK),
        (TIMER_MAGIC_DEFEND, VALUE_MAGIC_DEFEND),
    ] {
        if expired[timer] {
            effects.values[value] = 0;
        }
    }
    if expired[TIMER_SPEED_TIME] {
        effects.timers[TIMER_SPEED] = 0;
    }
}

fn tick_runtime_timers(effects: &mut RuntimeEffects, seconds: i32) -> [bool; 23] {
    let mut expired = [false; 23];
    for timer in 1..effects.timers.len() {
        let before = effects.timers[timer];
        if before > 0 {
            effects.timers[timer] = (before - seconds).max(0);
            expired[timer] = effects.timers[timer] == 0;
        }
    }
    expired
}

fn tick_received_skills(effects: &mut RuntimeEffects, seconds: i32) {
    if seconds <= 0 {
        return;
    }
    let mut expired = Vec::new();
    for skill_id in effects.received_skill_order.iter() {
        let Some(status) = effects.received_skills.get_mut(skill_id) else {
            continue;
        };
        if status.remaining_seconds > 0 {
            status.remaining_seconds = (status.remaining_seconds - seconds).max(0);
        }
        if status.remaining_seconds == 0 {
            expired.push(skill_id.clone());
        }
    }
    for skill_id in expired {
        effects.received_skills.remove(&skill_id);
    }
    effects
        .received_skill_order
        .retain(|skill_id| effects.received_skills.contains_key(skill_id));
}

fn clear_player_expiring_value_slots(effects: &mut RuntimeEffects) {
    // SpcOnTimer clears these backing values when the post-decrement client
    // timer equals one (not zero). Preserve that selected-build quirk.
    for (timer, value) in [
        (TIMER_LOWER_ATTACK, VALUE_LOWER_ATTACK),
        (TIMER_LOWER_DEFEND, VALUE_LOWER_DEFEND),
        (TIMER_LOWER_ACCURACY, VALUE_LOWER_ACCURACY),
        (TIMER_LOWER_DODGE, VALUE_LOWER_DODGE),
        (TIMER_SUCK, VALUE_SUCK),
        (TIMER_ACCURACY, VALUE_ACCURACY),
        (TIMER_DODGE, VALUE_DODGE),
        (TIMER_MAGIC_ATTACK, VALUE_MAGIC_ATTACK),
        (TIMER_MAGIC_DEFEND, VALUE_MAGIC_DEFEND),
    ] {
        if effects.timers[timer] == 1 {
            effects.values[value] = 0;
        }
    }
    if effects.timers[TIMER_SPEED_TIME] == 0 {
        effects.timers[TIMER_SPEED] = 0;
    }
    // SpcOnTimer explicitly clears Wu-turn states when their post-decrement
    // value is one, one boundary earlier than generic state timers.
    for timer in [TIMER_TURN_ATTACK_WU, TIMER_TURN_DEFEND_WU] {
        if effects.timers[timer] == 1 {
            effects.timers[timer] = 0;
        }
    }
}

fn expire_active_skill(effects: &mut RuntimeEffects, template: &SkillTemplate, level: &SkillLevel) {
    match template.func.as_str() {
        "1" => {
            if effect(level, "mana_life") > 0 {
                effects.values[VALUE_MANA_LIFE] = 0;
            }
            if effect(level, "thew_life") > 0 {
                effects.values[VALUE_THEW_LIFE] = 0;
            }
        }
        "4" => {
            let attack = level.attack.clone().unwrap_or_default();
            if attack.phys > 0 {
                effects.values[VALUE_REBOUND_ATTACK] = 0;
            }
            if attack.magic > 0 {
                effects.values[VALUE_REBOUND_MAGIC] = 0;
            }
            if level.stat_bonus.bonus_life > 0 {
                effects.values[VALUE_SUCK_LIFE] = 0;
            }
            if level.stat_bonus.bonus_mana > 0 {
                effects.values[VALUE_SUCK_MANA] = 0;
            }
        }
        "9" => {
            if effect(level, "speed") > 0 {
                effects.values[VALUE_APPEND_SPEED] = 0;
            }
            if effect(level, "fixup") > 0 {
                effects.values[VALUE_APPEND_FIXUP] = 0;
            }
            if effect(level, "faint") > 0 {
                effects.values[VALUE_APPEND_FAINT] = 0;
            }
        }
        _ => {}
    }
}

#[cfg(test)]
pub fn tick_player_effects(
    player: &mut PlayerState,
    catalogue: &SkillCatalogue,
    seconds: i32,
) -> EffectTickResult {
    tick_player_effects_with_items(player, catalogue, None, seconds)
}

pub fn tick_player_effects_with_item_catalogue(
    player: &mut PlayerState,
    catalogue: &SkillCatalogue,
    items: &crate::items::ItemCatalogue,
    seconds: i32,
) -> EffectTickResult {
    let mut result = tick_player_effects_with_items(player, catalogue, Some(items), seconds);
    if crate::equipment::refresh_turned_wu_relation(
        player,
        items,
        crate::inventory::source_local_day(),
    ) {
        result.changed = true;
    }
    result
}

fn tick_player_effects_with_items(
    player: &mut PlayerState,
    catalogue: &SkillCatalogue,
    items: Option<&crate::items::ItemCatalogue>,
    seconds: i32,
) -> EffectTickResult {
    if seconds <= 0 {
        return EffectTickResult::default();
    }
    let before = player.effects.clone();
    // The client-owned m_BeSkillList decrements independently of player
    // death, before it removes an entry whose counter reached zero.
    tick_received_skills(&mut player.effects, seconds);
    // `SpcOnTimer` decrements the physical-attack interval check `m_Check[9]`
    // once per source second.
    player.source_attack_check = player.source_attack_check.saturating_sub(seconds).max(0);
    // Keep the `m_TotalPoint` cache current for `formulas::add_exp` callers
    // that have no skill catalogue at hand.
    crate::skills::refresh_source_total_points(player, catalogue);
    if player.dead {
        return EffectTickResult {
            changed: before != player.effects,
            ..EffectTickResult::default()
        };
    }
    let before_life = player.life;
    let before_thew = player.thew;
    let before_mana = player.mana;
    let before_pet_life = player.inventory.equip[9].as_ref().map(|item| item.pet_life);
    let before_cooldowns = player
        .skills
        .iter()
        .map(|skill| skill.cooldown_ticks)
        .collect::<Vec<_>>();

    let stats_before = effective_player_stats(player, catalogue);
    let sitting_recovery =
        (player.entity_state == xlqy3_shared::models::EntityState::Sit).then(|| {
            sitting_recovery_rate(
                heart_method_sitting_bonus(player, catalogue),
                [
                    stats_before.life_max,
                    stats_before.thew_max,
                    stats_before.mana_max,
                ],
            )
        });
    let mana_share = player.perks.mana_regen_pct / 100.0;
    let mana_regen = (f64::from(stats_before.mana_max) * mana_share).round() as i32;
    // Windows `SpcOnTimer` applies food one source second at a time. The
    // per-second rate is replaced by the most recently used food while the
    // remaining totals accumulate, including the source's possible remainder
    // below that rate.
    for _ in 0..seconds {
        // GetSpcState-derived equipment restoration runs first on every
        // source SpcOnTimer second, before food and skill recovery.
        player.life = source_add_resource(
            player.life,
            player.equipment_restore[0].saturating_add(player.perks.hp_regen.round() as i32),
            stats_before.life_max,
        );
        player.thew = source_add_resource(
            player.thew,
            player.equipment_restore[1],
            stats_before.thew_max,
        );
        player.mana = source_add_resource(
            player.mana,
            player.equipment_restore[2].saturating_add(mana_regen),
            stats_before.mana_max,
        );
        if let Some([life, thew, mana]) = sitting_recovery {
            player.life = source_add_resource(player.life, life, stats_before.life_max);
            player.thew = source_add_resource(player.thew, thew, stats_before.thew_max);
            player.mana = source_add_resource(player.mana, mana, stats_before.mana_max);
        }
        for index in 0..3 {
            let rate = player.effects.food_per_second[index];
            if player.effects.food_total[index] >= rate {
                if rate > 0 {
                    match index {
                        0 => {
                            player.life =
                                source_add_resource(player.life, rate, stats_before.life_max)
                        }
                        1 => {
                            player.thew =
                                source_add_resource(player.thew, rate, stats_before.thew_max)
                        }
                        2 => {
                            player.mana =
                                source_add_resource(player.mana, rate, stats_before.mana_max)
                        }
                        _ => unreachable!(),
                    }
                    player.effects.food_total[index] -= rate;
                }
            }
        }
        let pet_rate = player.effects.pet_food_per_second;
        if player.effects.pet_food_total >= pet_rate && pet_rate > 0 {
            if let (Some(items), Some(pet)) = (items, player.inventory.equip[9].as_mut()) {
                // `AddPetLife` is a no-op for a dead pet. A live pet is capped
                // to the same level-scaled source maximum used by revival.
                if pet.kind == 8 && pet.pet_life != 0 {
                    if let Some(definition) = items.definition(&pet.name) {
                        let life_max = crate::crafting::source_pet_life_max(
                            pet,
                            definition,
                            items.pet_mount_rules(),
                        );
                        pet.pet_life = pet.pet_life.saturating_add(pet_rate).min(life_max);
                    }
                }
            }
            // Windows consumes `m_LifeAdd` whenever it reaches the current
            // positive `m_LifeSec`, even if AddPetLife itself is a no-op.
            player.effects.pet_food_total -= pet_rate;
        }
        player.effects.item_use_cooldown =
            player.effects.item_use_cooldown.saturating_sub(1).max(0);
    }
    if player.effects.timers[TIMER_RECOVER] > 0 {
        player.life = source_add_resource(
            player.life,
            player.effects.values[VALUE_RECOVER_LIFE].saturating_mul(seconds),
            stats_before.life_max,
        );
        player.thew = source_add_resource(
            player.thew,
            player.effects.values[VALUE_RECOVER_THEW].saturating_mul(seconds),
            stats_before.thew_max,
        );
        player.mana = source_add_resource(
            player.mana,
            player.effects.values[VALUE_RECOVER_MANA].saturating_mul(seconds),
            stats_before.mana_max,
        );
    }

    for skill in &mut player.skills {
        skill.cooldown_ticks = skill
            .cooldown_ticks
            .saturating_sub(u16::try_from(seconds).unwrap_or(u16::MAX));
    }
    let was_slowed = slowed(player);
    let was_rooted = player.effects.timers[TIMER_FIXUP] > 0;
    for immunity in [
        &mut player.effects.slow_immunity,
        &mut player.effects.root_immunity,
    ] {
        *immunity = immunity.saturating_sub(seconds).max(0);
    }
    tick_runtime_timers(&mut player.effects, seconds);
    grant_control_immunity(player, was_slowed, was_rooted);
    clear_player_expiring_value_slots(&mut player.effects);

    let active_ids = player
        .effects
        .active_skills
        .keys()
        .cloned()
        .collect::<Vec<_>>();
    let mut expired = Vec::new();
    for skill_id in active_ids {
        let Some(remaining) = player.effects.active_skills.get_mut(&skill_id) else {
            continue;
        };
        if *remaining == 0 {
            expired.push(skill_id);
        } else {
            *remaining = (*remaining - seconds).max(0);
        }
    }
    for skill_id in expired {
        if let Some(template) = catalogue.get_by_id(&skill_id) {
            if let Some(level) = level_for(player, template) {
                let owned_level = level.clone();
                expire_active_skill(&mut player.effects, template, &owned_level);
            }
        }
        player.effects.active_skills.remove(&skill_id);
        player
            .effects
            .active_skill_order
            .retain(|active_id| active_id != &skill_id);
    }

    clamp_player_resources(player, catalogue);

    let inventory_changed =
        player.inventory.equip[9].as_ref().map(|item| item.pet_life) != before_pet_life;
    EffectTickResult {
        life_added: player.life - before_life,
        thew_added: player.thew - before_thew,
        mana_added: player.mana - before_mana,
        inventory_changed,
        changed: before != player.effects
            || player
                .skills
                .iter()
                .map(|skill| skill.cooldown_ticks)
                .ne(before_cooldowns)
            || player.life != before_life
            || player.thew != before_thew
            || player.mana != before_mana
            || inventory_changed,
    }
}

pub fn tick_npc_effects(npc: &mut NpcInstance, tenths: i32) -> bool {
    if tenths <= 0 {
        return false;
    }
    let before = npc.effects.clone();
    let expired = tick_runtime_timers(&mut npc.effects, tenths);
    clear_expired_value_slots(&mut npc.effects, &expired);
    npc.effects != before
}

#[cfg(test)]
pub fn apply_damage_to_player(player: &mut PlayerState, damage: i32) -> AppliedPlayerDamage {
    apply_damage_to_player_with_maxima(player, damage, player.life_max, player.dander_max)
}

pub fn apply_damage_to_player_with_maxima(
    player: &mut PlayerState,
    damage: i32,
    life_max: i32,
    dander_max: i32,
) -> AppliedPlayerDamage {
    let requested = damage.max(1).min(life_max.max(1));
    player.dander = (player.dander + requested).clamp(0, dander_max);
    let mut remaining = requested;
    let mut mana_damage = 0;
    let mut thew_damage = 0;
    if player.effects.values[VALUE_MANA_LIFE] > 0 {
        mana_damage = remaining.min(player.mana);
        player.mana -= mana_damage;
        remaining -= mana_damage;
    }
    if remaining > 0 && player.effects.values[VALUE_THEW_LIFE] > 0 {
        thew_damage = remaining.min(player.thew);
        player.thew -= thew_damage;
        remaining -= thew_damage;
    }
    let life_damage = remaining.min(player.life);
    player.life -= life_damage;
    let killed = player.life <= 0;
    if killed {
        player.life = 0;
    }
    AppliedPlayerDamage {
        requested,
        life_damage,
        mana_damage,
        thew_damage,
        killed,
    }
}

/// Apply the selected immediate-hit rebound/recovery branch after damage.
///
/// `RecvSpcBeAttack`/`RecvSpcBeMagic` first damage the defender, then cap the
/// pre-diversion hit value to the defender's *remaining* life before applying
/// the integer rebound percentage. Fixed life/mana recovery runs only for a
/// physical hit. This helper deliberately does not decide attacker damage,
/// death state, attribution, or transport delivery; those are owned by the
/// later player/enemy combat dispatchers.
pub fn apply_on_hit_reaction(
    player: &mut PlayerState,
    catalogue: &SkillCatalogue,
    source_damage: i32,
    magical: bool,
) -> OnHitReaction {
    let rebound_slot = if magical {
        VALUE_REBOUND_MAGIC
    } else {
        VALUE_REBOUND_ATTACK
    };
    let rebound_percent = player.effects.values[rebound_slot].max(0);
    let rebound_basis = source_damage.max(0).min(player.life.max(0));
    let reflected_damage = rebound_basis.saturating_mul(rebound_percent) / 100;

    let mut life_restored = 0;
    let mut mana_restored = 0;
    if !magical {
        let stats = effective_player_stats(player, catalogue);
        let before_life = player.life;
        let before_mana = player.mana;
        player.life = source_add_resource(
            player.life,
            player.effects.values[VALUE_SUCK_LIFE].max(0),
            stats.life_max,
        );
        player.mana = source_add_resource(
            player.mana,
            player.effects.values[VALUE_SUCK_MANA].max(0),
            stats.mana_max,
        );
        life_restored = player.life - before_life;
        mana_restored = player.mana - before_mana;
    }

    OnHitReaction {
        reflected_damage,
        life_restored,
        mana_restored,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::{SkillAttack, SkillCosts, SkillStatBonus, SkillTiming, SkillUnlock};
    use std::collections::HashMap;
    use std::path::Path;
    use xlqy3_shared::models::SkillEntry;

    #[test]
    fn zero_item_use_cooldown_does_not_underflow_during_idle_effect_ticks() {
        // Arrange
        let mut player = PlayerState::default();
        let catalogue = SkillCatalogue::default();

        // Act
        tick_player_effects(&mut player, &catalogue, 30);

        // Assert
        assert_eq!(player.effects.item_use_cooldown, 0);
    }

    #[test]
    fn reset_all_cooldowns_puts_the_casting_skill_back_on_its_full_interval() {
        // Arrange
        let mut cool_level = level(5);
        cool_level.timing.cooldown = 30;
        cool_level.effects.insert("cool".into(), 4);
        let cool = template("1", "测试/冷却重置", cool_level.clone());
        let catalogue = catalogue_with(cool.clone());
        let mut player = PlayerState::default();
        player.skills = vec![
            SkillEntry {
                skill_id: cool.id.clone(),
                name: cool.name.clone(),
                level: 1,
                exp: 0,
                cooldown_ticks: 0,
            },
            SkillEntry {
                skill_id: "测试/其他".into(),
                name: "其他".into(),
                level: 1,
                exp: 0,
                cooldown_ticks: 25,
            },
        ]
        .into();

        // Act
        apply_player_skill(&mut player, &catalogue, &cool, &cool_level);

        // Assert
        assert_eq!(player.skills[0].cooldown_ticks, 30, "GameMain.cpp:2284");
        assert_eq!(player.skills[1].cooldown_ticks, 0);
        assert_eq!(player.effects.timers[TIMER_COOL], 4);
    }

    #[test]
    fn level_transition_refill_matches_the_published_effective_maxima() {
        // Arrange
        let mut player = PlayerState {
            life: 1,
            life_max: 430,
            thew: 2,
            thew_max: 210,
            mana: 3,
            mana_max: 360,
            ..PlayerState::default()
        };
        let catalogue = SkillCatalogue::default();

        // Act
        let stats = refill_player_resources_to_effective_max(&mut player, &catalogue);

        // Assert
        assert_eq!(player.life, stats.life_max);
        assert_eq!(player.thew, stats.thew_max);
        assert_eq!(player.mana, stats.mana_max);
    }

    fn item_catalogue() -> crate::items::ItemCatalogue {
        crate::items::ItemCatalogue::load(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../data")
                .as_path(),
        )
        .expect("source item catalogue")
    }

    fn template(function: &str, id: &str, level: SkillLevel) -> SkillTemplate {
        SkillTemplate {
            id: id.into(),
            name: id.into(),
            description: String::new(),
            profession: "释家".into(),
            school: String::new(),
            func: function.into(),
            func_name: String::new(),
            kind: 0,
            target: String::new(),
            target_code: String::new(),
            wu_xing: "NONE".into(),
            req_profession: String::new(),
            max_level: 1,
            damage_cap: 0,
            damage_hits: 0,
            attack_range: 0,
            move_code: 0,
            move_type: String::new(),
            direction: 1,
            position: 0,
            follow: 0,
            cast_action: 0,
            appendable: 0,
            unlock: SkillUnlock::default(),
            runtime_base: SkillLevel::default(),
            levels: vec![level],
            anim_timing: crate::skills::SkillAnimationTiming::default(),
            semantic: crate::skills::SkillSemantic::default(),
        }
    }

    fn level(duration: u16) -> SkillLevel {
        SkillLevel {
            req_level: 0,
            fight_point_cost: 0,
            req_numen: 0,
            req_skill: String::new(),
            req_skill_level: 0,
            req_item: String::new(),
            percent: 0,
            wu_xing_code: 0,
            summon: 0,
            appendable: 0,
            costs: SkillCosts::default(),
            attack: None,
            defend: None,
            stat_bonus: SkillStatBonus::default(),
            timing: SkillTiming {
                duration,
                ..Default::default()
            },
            effects: HashMap::new(),
        }
    }

    fn catalogue_with(template: SkillTemplate) -> SkillCatalogue {
        let mut catalogue = SkillCatalogue::default();
        catalogue
            .by_name
            .insert(template.name.clone(), template.clone());
        catalogue.by_id.insert(template.id.clone(), template);
        catalogue
    }

    #[test]
    fn source_merge_keeps_original_positive_and_negative_rules() {
        let mut current = 10;
        assert!(!merge_source_effect(&mut current, 9));
        assert_eq!(current, 10);
        assert!(merge_source_effect(&mut current, -4));
        assert_eq!(current, 6);
        assert!(merge_source_effect(&mut current, -10));
        assert_eq!(current, 0);
        let mut negative = -5;
        assert!(!merge_source_effect(&mut negative, -4));
        assert!(merge_source_effect(&mut negative, -7));
        assert_eq!(negative, -7);
        assert!(merge_source_effect(&mut negative, 20));
        assert_eq!(negative, -7);
    }

    #[test]
    fn pet_food_ticks_the_equipped_live_pet_and_never_revives_it() {
        let skills = SkillCatalogue::default();
        let items = item_catalogue();
        let definition = items
            .definitions()
            .find(|definition| definition.kind.source_id == 8)
            .expect("source pet definition");
        let mut player = PlayerState::default();
        let mut pet = items.new_slot(&definition.name, 1).expect("pet item");
        let life_max = crate::crafting::source_pet_life_max(
            &pet,
            definition,
            Some(crate::pet_mount::test_rules_shared()),
        );
        pet.pet_life = life_max - 5;
        player.inventory.equip[9] = Some(pet);
        player.effects.pet_food_total = 30;
        player.effects.pet_food_per_second = 10;

        let first = tick_player_effects_with_item_catalogue(&mut player, &skills, &items, 1);
        assert!(first.changed);
        assert!(first.inventory_changed);
        assert_eq!(
            player.inventory.equip[9].as_ref().unwrap().pet_life,
            life_max
        );
        assert_eq!(player.effects.pet_food_total, 20);

        player.inventory.equip[9].as_mut().unwrap().pet_life = 0;
        let second = tick_player_effects_with_item_catalogue(&mut player, &skills, &items, 1);
        assert!(!second.inventory_changed);
        assert_eq!(player.inventory.equip[9].as_ref().unwrap().pet_life, 0);
        assert_eq!(player.effects.pet_food_total, 10);
    }

    #[test]
    fn a_pet_brings_mana_back_every_second() {
        // Arrange
        let mut player = PlayerState {
            mana: 10,
            mana_max: 200,
            ..PlayerState::default()
        };
        player.perks.mana_regen_pct = 2.0;

        // Act
        tick_player_effects(&mut player, &SkillCatalogue::default(), 3);

        // Assert
        assert_eq!(player.mana, 22);
    }

    #[test]
    fn cool_effect_rearms_casting_skill_with_pet_cooldown_reduction() {
        // Arrange: 启娴仙子 (-10% cooldown) casting a "cool" reset skill with 100s CD.
        let mut cool = level(1);
        cool.timing.cooldown = 100;
        cool.effects.insert("cool".into(), 10);
        let template = template("1", "cool_reset", cool.clone());
        let catalogue = catalogue_with(template.clone());
        let mut player = PlayerState::default();
        player.perks.cooldown_reduce_pct = 10.0;
        player.skills.push(SkillEntry {
            skill_id: template.id.clone(),
            name: template.name.clone(),
            level: 1,
            exp: 0,
            cooldown_ticks: 0,
        });

        // Act
        assert!(apply_player_skill(&mut player, &catalogue, &template, &cool));

        // Assert: re-armed at 90s instead of raw 100s.
        assert_eq!(player.skills[0].cooldown_ticks, 90);
    }

    #[test]
    fn recover_ticks_before_expiry_and_caps_every_pool() {
        let mut recover = level(2);
        recover.stat_bonus.bonus_life = 8;
        recover.stat_bonus.bonus_thew = 7;
        recover.stat_bonus.bonus_mana = 6;
        let template = template("2", "recover", recover.clone());
        let catalogue = catalogue_with(template.clone());
        let mut player = PlayerState::default();
        player.life = 90;
        player.thew = 40;
        player.mana = 30;
        player.skills.push(SkillEntry {
            skill_id: template.id.clone(),
            name: template.name.clone(),
            level: 1,
            exp: 0,
            cooldown_ticks: 0,
        });
        assert!(apply_player_skill(
            &mut player,
            &catalogue,
            &template,
            &recover
        ));
        let first = tick_player_effects(&mut player, &catalogue, 1);
        assert_eq!(
            (first.life_added, first.thew_added, first.mana_added),
            (8, 7, 6)
        );
        let second = tick_player_effects(&mut player, &catalogue, 1);
        assert_eq!((player.life, player.thew, player.mana), (100, 50, 40));
        assert_eq!(second.life_added, 2);
        assert_eq!(player.effects.timers[TIMER_RECOVER], 0);
        assert_eq!(
            tick_player_effects(&mut player, &catalogue, 1).life_added,
            0
        );
    }

    #[test]
    fn sitting_recovers_two_percent_of_each_maximum_plus_heart_method() {
        // Arrange: 2600 life, 1000 体力, 100 法力; 心法 adds 5 法力.
        let heart_method = [0, 0, 5];
        let max = [2600, 1000, 100];

        // Act
        let rate = super::sitting_recovery_rate(heart_method, max);

        // Assert
        assert_eq!(rate, [52, 20, 7]);
    }

    #[test]
    fn sitting_recovers_at_least_one_point_of_a_tiny_pool() {
        // Arrange
        let max = [10, 0, 49];

        // Act
        let rate = super::sitting_recovery_rate([0; 3], max);

        // Assert
        assert_eq!(rate, [1, 1, 1]);
    }

    #[test]
    fn sitting_tick_adds_stat_fifths_and_learned_heart_method_recovery() {
        let mut heart_level = level(0);
        heart_level.costs.life = 6;
        heart_level.costs.thew = 7;
        heart_level.costs.mana = 8;
        let heart = template("0", "冥思", heart_level);
        let catalogue = catalogue_with(heart.clone());
        let mut player = PlayerState {
            body: 24,
            strength: 19,
            soul: 14,
            life: 50,
            life_max: 100,
            thew: 20,
            thew_max: 50,
            mana: 10,
            mana_max: 40,
            entity_state: xlqy3_shared::models::EntityState::Sit,
            ..PlayerState::default()
        };
        player.skills.push(SkillEntry {
            skill_id: heart.id,
            name: heart.name,
            level: 1,
            exp: 0,
            cooldown_ticks: 0,
        });

        let result = tick_player_effects(&mut player, &catalogue, 1);
        assert_eq!(
            (result.life_added, result.thew_added, result.mana_added),
            (8, 8, 9),
        );
        // 2% of 100/50/40 (at least 1) plus the 心法 6/7/8.
        assert_eq!((player.life, player.thew, player.mana), (58, 28, 19));

        player.entity_state = xlqy3_shared::models::EntityState::Stand;
        let result = tick_player_effects(&mut player, &catalogue, 1);
        assert_eq!(
            (result.life_added, result.thew_added, result.mana_added),
            (0, 0, 0),
        );
    }

    #[test]
    fn trans_life_is_immediate_and_caps_the_recipient() {
        let mut transfer = level(0);
        transfer.stat_bonus.bonus_life = 80;
        transfer.effects.insert("trans_life".into(), 1);
        let template = template("2", "transfer", transfer.clone());
        let catalogue = catalogue_with(template.clone());
        let mut recipient = PlayerState::default();
        recipient.life = 35;

        assert!(apply_player_skill(
            &mut recipient,
            &catalogue,
            &template,
            &transfer,
        ));
        assert_eq!(recipient.life, recipient.life_max);
        assert_eq!(recipient.effects.timers[TIMER_RECOVER], 0);
        assert!(!apply_player_skill(
            &mut recipient,
            &catalogue,
            &template,
            &transfer,
        ));
    }

    #[test]
    fn latest_recover_cast_replaces_rate_and_duration() {
        let mut first_level = level(5);
        first_level.stat_bonus.bonus_life = 20;
        let first = template("2", "first-recover", first_level.clone());
        let mut second_level = level(2);
        second_level.stat_bonus.bonus_life = 3;
        let second = template("2", "second-recover", second_level.clone());
        let mut catalogue = catalogue_with(first.clone());
        catalogue
            .by_name
            .insert(second.name.clone(), second.clone());
        catalogue.by_id.insert(second.id.clone(), second.clone());
        let mut player = PlayerState::default();
        player.life = 10;

        apply_player_skill(&mut player, &catalogue, &first, &first_level);
        apply_player_skill(&mut player, &catalogue, &second, &second_level);
        assert_eq!(player.effects.timers[TIMER_RECOVER], 2);
        assert_eq!(player.effects.values[VALUE_RECOVER_LIFE], 3);
        assert_eq!(
            tick_player_effects(&mut player, &catalogue, 1).life_added,
            3,
        );
    }

    #[test]
    fn active_enhance_stacks_by_skill_and_expires_without_stat_drift() {
        let mut first_level = level(2);
        first_level.attack = Some(SkillAttack {
            phys: 20,
            ..Default::default()
        });
        first_level.stat_bonus.bonus_life = 30;
        let first = template("1", "first", first_level.clone());
        let mut second_level = level(1);
        second_level.attack = Some(SkillAttack {
            phys: 7,
            ..Default::default()
        });
        let second = template("1", "second", second_level.clone());
        let mut catalogue = catalogue_with(first.clone());
        catalogue
            .by_name
            .insert(second.name.clone(), second.clone());
        catalogue.by_id.insert(second.id.clone(), second.clone());
        let mut player = PlayerState::default();
        for template in [&first, &second] {
            player.skills.push(SkillEntry {
                skill_id: template.id.clone(),
                name: template.name.clone(),
                level: 1,
                exp: 0,
                cooldown_ticks: 0,
            });
        }
        apply_player_skill(&mut player, &catalogue, &first, &first_level);
        apply_player_skill(&mut player, &catalogue, &second, &second_level);
        let active = effective_player_stats(&player, &catalogue);
        assert_eq!(active.attack.physical, player.phys_atk + 27);
        assert_eq!(active.life_max, player.life_max + 30);
        tick_player_effects(&mut player, &catalogue, 1);
        assert_eq!(
            effective_player_stats(&player, &catalogue).attack.physical,
            player.phys_atk + 27
        );
        tick_player_effects(&mut player, &catalogue, 1);
        assert_eq!(
            effective_player_stats(&player, &catalogue).attack.physical,
            player.phys_atk + 20
        );
        tick_player_effects(&mut player, &catalogue, 1);
        assert_eq!(
            effective_player_stats(&player, &catalogue).attack.physical,
            player.phys_atk
        );
    }

    #[test]
    fn passive_recalculation_is_assignment_based_across_every_runtime_boundary() {
        let mut passive_level_one = level(0);
        passive_level_one.attack = Some(SkillAttack {
            phys: 10,
            ..Default::default()
        });
        passive_level_one.defend = Some(SkillAttack {
            magic: 6,
            ..Default::default()
        });
        passive_level_one.stat_bonus.bonus_accuracy = 3;
        passive_level_one.stat_bonus.bonus_life = 20;
        passive_level_one.costs.life = 2;
        passive_level_one.costs.thew = 3;
        passive_level_one.costs.mana = 4;
        passive_level_one.effects.insert("super".into(), 2);
        let mut passive_level_two = passive_level_one.clone();
        passive_level_two.attack.as_mut().unwrap().phys = 25;
        passive_level_two.defend.as_mut().unwrap().magic = 11;
        passive_level_two.stat_bonus.bonus_accuracy = 8;
        passive_level_two.stat_bonus.bonus_life = 50;
        passive_level_two.effects.insert("super".into(), 4);
        let mut passive = template("0", "passive", passive_level_one);
        passive.max_level = 2;
        passive.levels.push(passive_level_two);

        let mut active_level = level(30);
        active_level.attack = Some(SkillAttack {
            phys: 7,
            ..Default::default()
        });
        active_level.stat_bonus.bonus_life = 5;
        active_level.effects.insert("super".into(), 9);
        let active = template("1", "active", active_level.clone());

        let mut catalogue = catalogue_with(passive.clone());
        catalogue
            .by_name
            .insert(active.name.clone(), active.clone());
        catalogue.by_id.insert(active.id.clone(), active.clone());

        let mut player = PlayerState::default();
        player.phys_atk = 100;
        player.magic_def = 40;
        player.accuracy = 20;
        player.life_max = 200;
        player.body = 10;
        player.strength = 15;
        player.soul = 20;
        player.skills = vec![
            SkillEntry {
                skill_id: passive.id.clone(),
                name: passive.name.clone(),
                level: 0,
                exp: 0,
                cooldown_ticks: 0,
            },
            SkillEntry {
                skill_id: active.id.clone(),
                name: active.name.clone(),
                level: 1,
                exp: 0,
                cooldown_ticks: 0,
            },
        ]
        .into();

        let learned_but_untrained = effective_player_stats(&player, &catalogue);
        assert_eq!(
            (
                learned_but_untrained.attack.physical,
                learned_but_untrained.defence.magical,
                learned_but_untrained.accuracy,
                learned_but_untrained.life_max,
                learned_but_untrained.critical_bonus,
            ),
            (100, 40, 20, 200, 0),
            "level-zero learning must not grant the catalogue's level-one row",
        );
        assert_eq!(
            source_sitting_recovery(&player, &catalogue),
            [2, 3, 4],
            "level-zero learning must not grant level-one meditation recovery",
        );

        player.skills[0].level = 1;
        let initial = effective_player_stats(&player, &catalogue);
        assert_eq!(
            (
                initial.attack.physical,
                initial.defence.magical,
                initial.accuracy,
                initial.life_max,
                initial.critical_bonus,
            ),
            (110, 46, 23, 220, 2),
        );
        assert_eq!(source_sitting_recovery(&player, &catalogue), [4, 6, 8]);
        assert_eq!(
            effective_player_stats(&player, &catalogue),
            initial,
            "a repeated read must not feed a derived total into the next pass",
        );

        player.skills[0].level = 2;
        let upgraded = effective_player_stats(&player, &catalogue);
        assert_eq!(
            (
                upgraded.attack.physical,
                upgraded.defence.magical,
                upgraded.accuracy,
                upgraded.life_max,
                upgraded.critical_bonus,
            ),
            (125, 51, 28, 250, 4),
            "upgrade replaces the selected level rather than retaining level one",
        );

        // An equipment/base rebuild replaces these checkpoints. The passive
        // contribution is then derived exactly once from the new base.
        player.phys_atk = 130;
        player.magic_def = 60;
        player.accuracy = 30;
        player.life_max = 240;
        let equipment_changed = effective_player_stats(&player, &catalogue);
        assert_eq!(
            (
                equipment_changed.attack.physical,
                equipment_changed.defence.magical,
                equipment_changed.accuracy,
                equipment_changed.life_max,
            ),
            (155, 71, 38, 290),
        );

        assert!(apply_player_skill(
            &mut player,
            &catalogue,
            &active,
            &active_level,
        ));
        let active_stats = effective_player_stats(&player, &catalogue);
        assert_eq!(
            (
                active_stats.attack.physical,
                active_stats.life_max,
                active_stats.critical_bonus,
            ),
            (162, 295, 13),
            "an active 会心 skill adds to, rather than replaces, the passive's 会心",
        );

        player.effects.values[VALUE_LOWER_ATTACK] = -12;
        player.effects.timers[TIMER_LOWER_ATTACK] = 10;
        clear_negative_effects(&mut player);
        assert_eq!(
            effective_player_stats(&player, &catalogue),
            active_stats,
            "dispel removes its transient slots without losing passive or active skill state",
        );

        player.map = "another-map".into();
        assert_eq!(
            effective_player_stats(&player, &catalogue),
            active_stats,
            "map movement does not duplicate or discard runtime skill state",
        );

        clear_player_effects_on_death(&mut player);
        assert_eq!(
            effective_player_stats(&player, &catalogue),
            active_stats,
            "death freezes beneficial active-skill lifetimes and retains passives",
        );

        clear_transient_effects(&mut player);
        let reconnected = effective_player_stats(&player, &catalogue);
        assert_eq!(
            (
                reconnected.attack.physical,
                reconnected.defence.magical,
                reconnected.accuracy,
                reconnected.life_max,
                reconnected.critical_bonus,
            ),
            (155, 71, 38, 290, 4),
            "reconnect clears active effects but rebuilds durable passives",
        );
        player.life = 1_000;
        clamp_player_resources(&mut player, &catalogue);
        assert_eq!(player.life, 290);

        // `equipment::recalculate_player` stores the durable flag-adjusted
        // checkpoint. Recover its pre-flag value, add the passive, and then
        // apply the flag once, matching GetSpcState order.
        player.phys_atk = 260;
        player.magic_def = 120;
        player.life_max = 480;
        player.dander_max = 240;
        player.source_flags[crate::source_flags::DOUBLE_ATTACK] = 60;
        player.source_flags[crate::source_flags::DOUBLE_DEFENCE] = 60;
        player.source_flags[crate::source_flags::DOUBLE_LIFE] = 60;
        let flagged = effective_player_stats(&player, &catalogue);
        assert_eq!(
            (
                flagged.attack.physical,
                flagged.defence.magical,
                flagged.life_max,
                flagged.dander_max,
            ),
            (310, 142, 580, 290),
            "durable flags apply after passive stats and do not double rage",
        );
    }

    #[test]
    fn active_enhance_omits_poison_and_a_later_zero_skill_keeps_critical() {
        let mut first_level = level(10);
        first_level.attack = Some(SkillAttack {
            poison: 99,
            ..Default::default()
        });
        first_level.effects.insert("super".into(), 12);
        let first = template("1", "critical-first", first_level.clone());
        let second_level = level(10);
        let second = template("1", "zero-second", second_level.clone());
        let mut catalogue = catalogue_with(first.clone());
        catalogue
            .by_name
            .insert(second.name.clone(), second.clone());
        catalogue.by_id.insert(second.id.clone(), second.clone());
        let mut player = PlayerState::default();
        player.poison_atk = 7;
        for template in [&first, &second] {
            player.skills.push(SkillEntry {
                skill_id: template.id.clone(),
                name: template.name.clone(),
                level: 1,
                exp: 0,
                cooldown_ticks: 0,
            });
        }

        apply_player_skill(&mut player, &catalogue, &first, &first_level);
        apply_player_skill(&mut player, &catalogue, &second, &second_level);
        let effective = effective_player_stats(&player, &catalogue);
        assert_eq!(effective.attack.poison, 7);
        assert_eq!(effective.critical_bonus, 12);
    }

    #[test]
    fn source_speed_state_uses_resulting_speed_and_expires_without_drift() {
        let mut slow = level(2);
        slow.effects.insert("speed".into(), -2);
        let template = template("3", "slow", slow.clone());
        let catalogue = catalogue_with(template.clone());
        let mut player = PlayerState::default();
        player.speed = 4;

        assert!(apply_player_skill(
            &mut player,
            &catalogue,
            &template,
            &slow,
        ));
        assert_eq!(player.speed, 4);
        assert_eq!(player.effects.timers[TIMER_SPEED], 2);
        assert_eq!(effective_player_speed(&player), 2);
        assert_eq!(
            crate::movement::begin_run(&mut player, 2),
            crate::movement::RunStart::Started
        );
        tick_player_effects(&mut player, &catalogue, 1);
        assert_eq!(effective_player_speed(&player), 2);
        tick_player_effects(&mut player, &catalogue, 1);
        assert_eq!(effective_player_speed(&player), 4);
        assert_eq!(player.speed, 4);
    }

    /// A player and a monster attack that slows by 2 and roots, both for 2 s.
    fn slowing_attack() -> (PlayerState, SkillCatalogue, SkillTemplate, SkillLevel) {
        let mut hit = level(2);
        hit.effects.insert("speed".into(), -2);
        hit.effects.insert("fixup".into(), 2);
        let template = template("3", "slow", hit.clone());
        let catalogue = catalogue_with(template.clone());
        let player = PlayerState {
            speed: 4,
            ..PlayerState::default()
        };
        (player, catalogue, template, hit)
    }

    #[test]
    fn a_second_hit_neither_extends_nor_deepens_slow_and_root() {
        // Arrange
        let (mut player, catalogue, template, hit) = slowing_attack();
        apply_npc_skill_to_player(&mut player, &catalogue, &template, &hit, 1);
        tick_player_effects(&mut player, &catalogue, 1);

        // Act
        apply_npc_skill_to_player(&mut player, &catalogue, &template, &hit, 1);

        // Assert
        assert_eq!(effective_player_speed(&player), 2);
        assert_eq!(player.effects.timers[TIMER_SPEED_TIME], 1);
        assert_eq!(player.effects.timers[TIMER_FIXUP], 1);
    }

    fn monster() -> NpcInstance {
        NpcInstance {
            id: String::new(),
            spawn_id: String::new(),
            entity_kind: Default::default(),
            chr_file: String::new(),
            direction: 0,
            state: Default::default(),
            interaction: Default::default(),
            source_action: 0,
            anchor_x: 0,
            anchor_y: 0,
            has_anchor: false,
            home_x: 0,
            home_y: 0,
            provenance: Default::default(),
            template: Default::default(),
            element: WuXing::None,
            hp: 1,
            x: 0,
            y: 0,
            relive_timer: 0,
            temporary_lifetime_secs: 0,
            ai_timer: 0,
            death_effect_cleanup_pending: false,
            effects: Default::default(),
            target_player: String::new(),
            owner_name: String::new(),
            target_kind: Default::default(),
            owned_target_id: String::new(),
            active_ai: false,
            contributions: Vec::new(),
        }
    }

    /// The pause is the players' alone: a monster can be slowed and rooted
    /// again at once.
    #[test]
    fn a_monster_gets_no_immunity_after_a_slow_or_root() {
        // Arrange
        let (_, _, template, hit) = slowing_attack();
        let mut npc = monster();
        assert!(apply_npc_skill(&mut npc, &template, &hit));
        let first = npc.effects.clone();
        while npc.effects.timers[TIMER_SPEED_TIME] > 0 || npc.effects.timers[TIMER_FIXUP] > 0 {
            tick_npc_effects(&mut npc, 1);
        }

        // Act
        let again = apply_npc_skill(&mut npc, &template, &hit);

        // Assert
        assert!(again);
        assert_eq!(npc.effects.timers, first.timers);
        assert_eq!(npc.effects.slow_immunity, 0);
        assert_eq!(npc.effects.root_immunity, 0);
    }

    #[test]
    fn hits_right_after_slow_and_root_ended_do_not_reapply_them() {
        // Arrange
        let (mut player, catalogue, template, hit) = slowing_attack();
        apply_npc_skill_to_player(&mut player, &catalogue, &template, &hit, 1);
        tick_player_effects(&mut player, &catalogue, 2);
        tick_player_effects(&mut player, &catalogue, 1);

        // Act
        apply_npc_skill_to_player(&mut player, &catalogue, &template, &hit, 1);

        // Assert
        assert_eq!(effective_player_speed(&player), 4);
        assert_eq!(player.effects.timers[TIMER_FIXUP], 0);
    }

    #[test]
    fn slow_and_root_land_again_once_the_immunity_is_over() {
        // Arrange
        let (mut player, catalogue, template, hit) = slowing_attack();
        apply_npc_skill_to_player(&mut player, &catalogue, &template, &hit, 1);
        tick_player_effects(&mut player, &catalogue, 2);
        tick_player_effects(&mut player, &catalogue, CONTROL_IMMUNITY_SECONDS);

        // Act
        apply_npc_skill_to_player(&mut player, &catalogue, &template, &hit, 1);

        // Assert
        assert_eq!(effective_player_speed(&player), 2);
        assert_eq!(player.effects.timers[TIMER_FIXUP], 2);
    }

    #[test]
    fn an_ended_speed_buff_grants_no_slow_immunity() {
        // Arrange
        let (mut player, catalogue, _, _) = slowing_attack();
        activate_player_speed(&mut player, 2, 1);

        // Act
        tick_player_effects(&mut player, &catalogue, 1);

        // Assert
        assert_eq!(player.effects.slow_immunity, 0);
    }

    #[test]
    fn cleansing_slow_and_root_also_grants_the_immunity() {
        // Arrange
        let (mut player, catalogue, template, hit) = slowing_attack();
        apply_npc_skill_to_player(&mut player, &catalogue, &template, &hit, 1);

        // Act
        clear_negative_effects(&mut player);

        // Assert
        assert_eq!(player.effects.slow_immunity, CONTROL_IMMUNITY_SECONDS);
        assert_eq!(player.effects.root_immunity, CONTROL_IMMUNITY_SECONDS);
    }

    #[test]
    fn wedding_outfit_forces_speed_two_over_mounts_and_speed_buffs() {
        // Arrange
        let mut player = PlayerState::default();
        player.speed = 6;
        player.effects.timers[TIMER_SPEED] = 8;
        player.effects.timers[TIMER_SPEED_TIME] = 10;
        player.cloth_appearance = 8 << 8;

        // Act
        let speed = effective_player_speed(&player);

        // Assert
        assert_eq!(speed, SOURCE_WEDDING_SPEED);
    }

    #[test]
    fn ordinary_transform_outfits_keep_their_speed() {
        // Arrange
        let mut player = PlayerState::default();
        player.speed = 6;
        player.cloth_appearance = (7 << 8) | 0xff;

        // Act
        let speed = effective_player_speed(&player);

        // Assert
        assert_eq!(speed, 6);
    }

    #[test]
    fn wu_turn_clears_at_the_source_post_decrement_one_boundary() {
        let mut turn = level(3);
        turn.effects.insert("attack_wu".into(), 1);
        let template = template("8", "turn", turn.clone());
        let catalogue = catalogue_with(template.clone());
        let mut player = PlayerState::default();
        player.wu_xing_atk = WuXing::Metal;
        player.skills.push(SkillEntry {
            skill_id: template.id.clone(),
            name: template.name.clone(),
            level: 1,
            exp: 0,
            cooldown_ticks: 0,
        });

        apply_player_skill(&mut player, &catalogue, &template, &turn);
        assert_eq!(
            effective_player_stats(&player, &catalogue).attack_element,
            WuXing::Fire,
        );
        tick_player_effects(&mut player, &catalogue, 1);
        assert_eq!(player.effects.timers[TIMER_TURN_ATTACK_WU], 2);
        tick_player_effects(&mut player, &catalogue, 1);
        assert_eq!(player.effects.timers[TIMER_TURN_ATTACK_WU], 0);
        assert_eq!(
            effective_player_stats(&player, &catalogue).attack_element,
            WuXing::Metal,
        );
    }

    #[test]
    fn weaker_lower_effect_does_not_refresh_the_stronger_timer() {
        let mut strong_level = level(5);
        strong_level.attack = Some(SkillAttack {
            phys: -30,
            ..Default::default()
        });
        let strong = template("6", "strong", strong_level.clone());
        let mut weak_level = level(9);
        weak_level.attack = Some(SkillAttack {
            phys: -20,
            ..Default::default()
        });
        let weak = template("6", "weak", weak_level.clone());
        let catalogue = catalogue_with(strong.clone());
        let mut player = PlayerState::default();

        apply_player_skill(&mut player, &catalogue, &strong, &strong_level);
        apply_player_skill(&mut player, &catalogue, &weak, &weak_level);
        assert_eq!(player.effects.values[VALUE_LOWER_ATTACK], -30);
        assert_eq!(player.effects.timers[TIMER_LOWER_ATTACK], 5);
    }

    #[test]
    fn self_area_non_damage_lower_skill_applies_positive_dodge_as_owned_status() {
        // Arrange
        let mut skill_level = level(600);
        skill_level.effects.insert("dodge".into(), 5);
        let mut skill = template("6", "释家/密宗/003", skill_level.clone());
        skill.target = "SELF_OR_CASTER_AREA".into();
        let catalogue = catalogue_with(skill.clone());
        let mut player = PlayerState::default();

        // Act
        let changed = apply_player_skill(&mut player, &catalogue, &skill, &skill_level);

        // Assert
        assert!(changed);
        assert_eq!(player.effects.values[VALUE_DODGE], 5);
        assert_eq!(player.effects.timers[TIMER_DODGE], 600);
        assert_eq!(player.effects.active_skills["释家/密宗/003"], 600);
    }

    #[test]
    fn unchain_clears_source_state_range_but_preserves_shield_and_speed_slots() {
        let mut player = PlayerState::default();
        player.effects.timers[TIMER_SPEED] = 2;
        for timer in 1..player.effects.timers.len() {
            player.effects.timers[timer] = 9;
        }
        player.effects.values[VALUE_LOWER_ATTACK] = -20;
        player.effects.values[VALUE_MAGIC_DEFEND] = -30;
        player.effects.values[VALUE_ACCURACY] = -4;
        player.effects.values[VALUE_DODGE] = 6;
        player.effects.values[VALUE_SUCK] = 80;

        clear_negative_effects(&mut player);
        assert_eq!(player.effects.timers[TIMER_SPEED], 2);
        assert_eq!(player.effects.timers[TIMER_SUCK], 9);
        for timer in 1..player.effects.timers.len() {
            if timer != TIMER_SUCK {
                assert_eq!(player.effects.timers[timer], 0, "timer {timer}");
            }
        }
        assert_eq!(player.effects.values[VALUE_LOWER_ATTACK], 0);
        assert_eq!(player.effects.values[VALUE_MAGIC_DEFEND], 0);
        assert_eq!(player.effects.values[VALUE_ACCURACY], 0);
        assert_eq!(player.effects.values[VALUE_DODGE], 6);
        assert_eq!(player.effects.values[VALUE_SUCK], 80);
    }

    #[test]
    fn mana_then_thew_absorb_damage_before_life_and_rage_uses_full_hit() {
        let mut player = PlayerState::default();
        player.life = 80;
        player.mana = 20;
        player.thew = 15;
        player.dander = 0;
        player.effects.values[VALUE_MANA_LIFE] = 1;
        player.effects.values[VALUE_THEW_LIFE] = 1;
        let applied = apply_damage_to_player(&mut player, 50);
        assert_eq!(applied.mana_damage, 20);
        assert_eq!(applied.thew_damage, 15);
        assert_eq!(applied.life_damage, 15);
        assert_eq!(player.life, 65);
        assert_eq!(player.dander, 50);
    }

    #[test]
    fn rebound_uses_post_hit_life_and_physical_recovery_caps_resources() {
        let catalogue = SkillCatalogue::default();
        let mut player = PlayerState::default();
        player.life = 70;
        player.mana_max = 100;
        player.mana = 90;
        player.effects.values[VALUE_REBOUND_ATTACK] = 25;
        player.effects.values[VALUE_REBOUND_MAGIC] = 40;
        player.effects.values[VALUE_SUCK_LIFE] = 40;
        player.effects.values[VALUE_SUCK_MANA] = 20;

        let physical = apply_on_hit_reaction(&mut player, &catalogue, 50, false);
        assert_eq!(
            physical,
            OnHitReaction {
                reflected_damage: 12,
                life_restored: 30,
                mana_restored: 10,
            }
        );
        assert_eq!((player.life, player.mana), (100, 100));

        player.life = 30;
        player.mana = 20;
        let magical = apply_on_hit_reaction(&mut player, &catalogue, 50, true);
        assert_eq!(magical.reflected_damage, 12);
        assert_eq!((magical.life_restored, magical.mana_restored), (0, 0));
        assert_eq!((player.life, player.mana), (30, 20));
    }

    #[test]
    fn reconnect_clears_every_transient_effect_while_death_clears_bad_slots() {
        let mut player = PlayerState::default();
        player.effects.values[VALUE_LOWER_ATTACK] = -40;
        player.effects.values[VALUE_SUCK] = 80;
        player.effects.timers[TIMER_LOWER_ATTACK] = 30;
        player.effects.timers[TIMER_SUCK] = 20;
        player.effects.active_skills.insert("buff".into(), 10);
        clear_player_effects_on_death(&mut player);
        assert_eq!(player.effects.values[VALUE_LOWER_ATTACK], 0);
        // The selected SendSpcDie path clears the shield timer but leaves the
        // server shield value; this source quirk is intentional.
        assert_eq!(player.effects.values[VALUE_SUCK], 80);
        assert_eq!(player.effects.timers[TIMER_SUCK], 0);
        assert_eq!(player.effects.active_skills["buff"], 10);
        player.life = 0;
        player.dead = true;
        let catalogue = SkillCatalogue::default();
        tick_player_effects(&mut player, &catalogue, 1);
        assert_eq!(player.effects.active_skills["buff"], 10);
        clear_transient_effects(&mut player);
        assert_eq!(player.effects, RuntimeEffects::default());
    }

    #[test]
    fn status_lists_preserve_first_activation_and_source_refresh_rules() {
        let mut effects = RuntimeEffects::default();
        assert!(activate_owned_skill(&mut effects, "owned/a", 8));
        assert!(activate_owned_skill(&mut effects, "owned/b", 4));
        assert!(activate_owned_skill(&mut effects, "owned/a", 12));
        assert_eq!(effects.active_skill_order, ["owned/a", "owned/b"]);
        assert_eq!(effects.active_skills["owned/a"], 12);

        assert!(record_received_skill(&mut effects, "received/a", 3, 9));
        assert!(record_received_skill(&mut effects, "received/b", 1, 7));
        assert!(!record_received_skill(&mut effects, "received/a", 2, 99));
        assert_eq!(effects.received_skill_order, ["received/a", "received/b"]);
        assert_eq!(effects.received_skills["received/a"].level, 3);
        assert_eq!(effects.received_skills["received/a"].remaining_seconds, 9);
        assert!(record_received_skill(&mut effects, "received/a", 4, 20));
        assert_eq!(effects.received_skill_order, ["received/a", "received/b"]);
        assert_eq!(effects.received_skills["received/a"].level, 4);
        assert_eq!(effects.received_skills["received/a"].remaining_seconds, 20);
    }

    #[test]
    fn status_list_ticks_match_owned_and_received_windows_expiry_edges() {
        let source = template("4", "owned", level(1));
        let catalogue = catalogue_with(source);
        let mut player = PlayerState::default();
        player.skills.push(SkillEntry {
            skill_id: "owned".into(),
            name: "owned".into(),
            level: 1,
            ..SkillEntry::default()
        });
        activate_owned_skill(&mut player.effects, "owned", 1);
        record_received_skill(&mut player.effects, "received", 1, 2);

        tick_player_effects(&mut player, &catalogue, 1);
        assert_eq!(player.effects.active_skills["owned"], 0);
        assert_eq!(
            player.effects.received_skills["received"].remaining_seconds,
            1
        );
        tick_player_effects(&mut player, &catalogue, 1);
        assert!(!player.effects.active_skills.contains_key("owned"));
        assert!(!player.effects.received_skills.contains_key("received"));

        record_received_skill(&mut player.effects, "received/dead", 1, 1);
        player.dead = true;
        assert!(tick_player_effects(&mut player, &catalogue, 1).changed);
        assert!(!player.effects.received_skills.contains_key("received/dead"));
    }

    #[test]
    fn npc_lower_duration_uses_source_ten_unit_rounding() {
        let mut lower = level(30);
        lower.attack = Some(SkillAttack {
            phys: -90,
            magic: -70,
            ..Default::default()
        });
        lower.defend = Some(SkillAttack {
            magic: -60,
            ..Default::default()
        });
        let template = template("6", "lower", lower.clone());
        let mut npc = monster();
        assert!(apply_npc_skill(&mut npc, &template, &lower));
        assert_eq!(npc.effects.values[VALUE_LOWER_ATTACK], -90);
        assert_eq!(npc.effects.timers[TIMER_LOWER_ATTACK], 40);
        assert_eq!(npc.effects.values[VALUE_MAGIC_ATTACK], 0);
        assert_eq!(npc.effects.values[VALUE_MAGIC_DEFEND], 0);
        assert_eq!(npc.effects.timers[TIMER_MAGIC_ATTACK], 0);
        assert_eq!(npc.effects.timers[TIMER_MAGIC_DEFEND], 0);
        tick_npc_effects(&mut npc, 39);
        assert_eq!(npc.effects.values[VALUE_LOWER_ATTACK], -90);
        tick_npc_effects(&mut npc, 1);
        assert_eq!(npc.effects.values[VALUE_LOWER_ATTACK], 0);
    }

    #[test]
    fn a_buff_released_after_its_ready_delay_counts_from_cast_start() {
        // Arrange: 持续时间 60 s loaded at release after a 3 s 施法时间.
        let mut effects = RuntimeEffects::default();
        activate_owned_skill(&mut effects, "道家/测试/001", 60);

        // Act.
        let aged = age_owned_skill_from_cast_start(&mut effects, "道家/测试/001", 60, 3);

        // Assert: m_LastTimer = m_Last at cast (GameMain.cpp:1911-1912) has
        // already run down through the ready phase.
        assert!(aged);
        assert_eq!(effects.active_skills["道家/测试/001"], 57);
    }

    fn source_catalogue() -> SkillCatalogue {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        SkillCatalogue::load_required(&data).expect("required catalogue")
    }

    fn learned(template: &SkillTemplate, level: u8) -> SkillEntry {
        SkillEntry {
            skill_id: template.id.clone(),
            name: template.name.clone(),
            level,
            exp: 0,
            cooldown_ticks: 0,
        }
    }

    /// Every BASIC skill of `profession`, sorted by id like a new
    /// character's list, with `focus` at `focus_level` and the rest at 1.
    fn profession_passives(
        catalogue: &SkillCatalogue,
        profession: &str,
        focus: &str,
        focus_level: u8,
    ) -> Vec<SkillEntry> {
        let mut passives: Vec<&SkillTemplate> = catalogue
            .by_id
            .values()
            .filter(|template| {
                template.profession == profession
                    && source_skill_function(template) == Some(SourceSkillFunction::Passive)
            })
            .collect();
        passives.sort_by(|a, b| a.id.cmp(&b.id));
        passives
            .into_iter()
            .map(|template| {
                let level = if template.id == focus { focus_level } else { 1 };
                learned(template, level)
            })
            .collect()
    }

    // Original 会心 per level 1..=10 (Skill/<id>.txt [1]..[10]). 圣地诀 [10]
    // reads `会心=` (empty, i.e. 0) in the source; data restores the linear 10.
    const CRITICAL_PASSIVES: [(&str, &str, &str, [i32; 10]); 3] = [
        (
            "道家/剑术/002",
            "圣地诀",
            "道家",
            [1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
        ),
        (
            "释家/武道/007",
            "梵圣真意",
            "释家",
            [1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
        ),
        (
            "儒家/电系/004",
            "大衍天雷",
            "儒家",
            [1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
        ),
    ];

    #[test]
    fn critical_passives_grant_their_source_value_at_every_level() {
        for (id, name, _, expected) in CRITICAL_PASSIVES {
            // Arrange
            let catalogue = source_catalogue();
            let template = catalogue.get_by_id(id).expect(name).clone();
            assert_eq!(template.name, name);
            assert_eq!(usize::from(template.max_level), expected.len());

            for level in 0..=template.max_level {
                let player = PlayerState {
                    skills: vec![learned(&template, level)].into(),
                    ..PlayerState::default()
                };

                // Act
                let stats = effective_player_stats(&player, &catalogue);

                // Assert
                let want = if level == 0 {
                    0
                } else {
                    expected[usize::from(level - 1)]
                };
                assert_eq!(stats.critical_bonus, want, "{name} level {level}");
            }
        }
    }

    #[test]
    fn critical_passives_survive_later_basic_skills_without_critical() {
        // Arrange: the whole class passive list, where later ids such as
        // 灵水诀 / 本命真源 / the 禅宗 passives carry no 会心 row. 大衍天雷 is
        // the last 儒家 passive; there an active later ENHANCE (偷天换日)
        // without 会心 used to reset it.
        let catalogue = source_catalogue();
        for (id, name, profession, expected) in CRITICAL_PASSIVES {
            for level in 1..=10u8 {
                let mut player = PlayerState {
                    skills: profession_passives(&catalogue, profession, id, level).into(),
                    ..PlayerState::default()
                };
                if player.skills.last().map(|skill| skill.skill_id.as_str()) == Some(id) {
                    let enhance = catalogue.get_by_id("儒家/电系/005").expect("偷天换日");
                    assert_eq!(effect(&enhance.levels[0], "super"), 0);
                    player.skills.push(learned(enhance, 1));
                    activate_owned_skill(&mut player.effects, &enhance.id, 60);
                }
                assert!(player.skills.len() > 1, "{profession} has several passives");
                assert_ne!(
                    player.skills.last().map(|skill| skill.skill_id.as_str()),
                    Some(id),
                    "a zero-会心 skill must follow {name}",
                );

                // Act
                let stats = effective_player_stats(&player, &catalogue);

                // Assert
                assert_eq!(
                    stats.critical_bonus,
                    expected[usize::from(level - 1)],
                    "{name} level {level} with every {profession} passive learned",
                );
            }
        }
    }

    #[test]
    fn bodhi_qi_passive_raises_accuracy_at_every_level() {
        // Arrange: 菩提一气 命中率 per level 1..=10 in the source.
        let catalogue = source_catalogue();
        let template = catalogue
            .get_by_id("释家/武道/006")
            .expect("菩提一气")
            .clone();
        assert_eq!(template.name, "菩提一气");
        let base = PlayerState {
            accuracy: 40,
            ..PlayerState::default()
        };

        for level in 0..=template.max_level {
            let player = PlayerState {
                skills: vec![learned(&template, level)].into(),
                ..base.clone()
            };

            // Act
            let stats = effective_player_stats(&player, &catalogue);

            // Assert
            assert_eq!(
                stats.accuracy,
                40 + i32::from(level),
                "菩提一气 level {level}"
            );
        }
    }
}
