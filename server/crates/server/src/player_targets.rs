//! A player's references to NPC targets (basic attack, combat object,
//! pending skill casts and impacts), and clearing them when the targets
//! go away. Used by the world (removed NPCs) and by sessions.

use std::collections::HashSet;

use xlqy3_shared::models::PlayerState;

/// The basic-attack phase of a player that is not attacking.
pub(crate) const BASIC_ATTACK_IDLE: u8 = 0;

pub(crate) fn clear_basic_attack(player: &mut PlayerState) {
    player.attack.basic_attack_target.clear();
    player.attack.basic_attack_phase = BASIC_ATTACK_IDLE;
    player.attack.basic_attack_action = 0;
    player.attack.basic_attack_cycle_started = None;
    player.attack.basic_attack_action_until = None;
    player.attack.basic_attack_deadline = None;
    player.attack.basic_attack_forced = false;
}

pub(crate) fn cancel_pending_skill_cast(player: &mut PlayerState) -> bool {
    // Explicit Stand/death/relocation also end the actor tail, not its released effects.
    player.cast.skill_release_tail = None;
    player.cast.pending_skill_cast.take().is_some()
}

pub(crate) fn clear_npc_target_references(
    player: &mut PlayerState,
    removed: impl Fn(&str) -> bool,
) -> bool {
    let mut changed = false;
    if removed(&player.attack.basic_attack_target) {
        clear_basic_attack(player);
        changed = true;
    }
    // KmGame::DeleteSpcObj (GameMain.cpp:4146) clears `m_Spc.m_Object`.
    if removed(&player.attack.combat_object) {
        player.attack.combat_object.clear();
        changed = true;
    }
    if player
        .cast
        .pending_skill_cast
        .as_ref()
        .is_some_and(|cast| removed(&cast.target_id))
    {
        changed |= cancel_pending_skill_cast(player);
    }
    let previous_impacts = player.cast.pending_skill_impacts.len();
    player
        .cast
        .pending_skill_impacts
        .retain(|impact| !removed(&impact.target_id));
    changed |= player.cast.pending_skill_impacts.len() != previous_impacts;

    let retained_tokens = player
        .cast
        .pending_skill_impacts
        .iter()
        .map(|impact| impact.cast_token)
        .collect::<HashSet<_>>();
    let previous_budgets = player.cast.pending_skill_impact_budgets.len();
    player
        .cast
        .pending_skill_impact_budgets
        .retain(|budget| retained_tokens.contains(&budget.cast_token));
    changed |= player.cast.pending_skill_impact_budgets.len() != previous_budgets;
    changed
}

pub(crate) fn clear_removed_npc_targets(
    player: &mut PlayerState,
    removed: &HashSet<String>,
) -> bool {
    clear_npc_target_references(player, |target| removed.contains(target))
}
