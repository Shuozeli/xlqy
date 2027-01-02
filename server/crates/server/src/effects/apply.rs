use super::received::StatusOutcome;
use super::stats::{activate_player_speed, effect, level_for, set_timed_value};
use super::*;

pub(super) fn crowd_control_immune(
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

pub(super) fn apply_attack_statuses(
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

pub(super) fn apply_player_skill_inner(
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

pub(super) fn apply_self_lower_values(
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

pub(super) fn apply_lower_values(effects: &mut RuntimeEffects, level: &SkillLevel, duration: i32) -> bool {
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

pub(super) fn apply_npc_lower_values(effects: &mut RuntimeEffects, level: &SkillLevel, duration: i32) -> bool {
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

