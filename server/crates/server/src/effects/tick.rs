use super::stats::{effect, level_for};
use super::*;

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
pub(super) fn grant_control_immunity(player: &mut PlayerState, was_slowed: bool, was_rooted: bool) {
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

pub(super) fn clear_expired_value_slots(effects: &mut RuntimeEffects, expired: &[bool; 23]) {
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

pub(super) fn tick_runtime_timers(effects: &mut RuntimeEffects, seconds: i32) -> [bool; 23] {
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

pub(super) fn tick_received_skills(effects: &mut RuntimeEffects, seconds: i32) {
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

pub(super) fn clear_player_expiring_value_slots(effects: &mut RuntimeEffects) {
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

pub(super) fn expire_active_skill(effects: &mut RuntimeEffects, template: &SkillTemplate, level: &SkillLevel) {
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

pub(super) fn tick_player_effects_with_items(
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

