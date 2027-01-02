use super::*;

pub(super) fn level_for<'a>(player: &PlayerState, template: &'a SkillTemplate) -> Option<&'a SkillLevel> {
    let learned = player.skills.iter().find(|skill| {
        skill.skill_id == template.id || (skill.skill_id.is_empty() && skill.name == template.name)
    })?;
    template
        .levels
        .get(usize::from(learned.level.checked_sub(1)?))
}

pub(super) fn effect(level: &SkillLevel, key: &str) -> i32 {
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

pub(super) fn set_timed_value(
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

pub(super) fn activate_player_speed(player: &mut PlayerState, modifier: i32, duration: i32) -> bool {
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

