//! Owner 定身/眩晕/免疫 enforcement (see `xlqy_core::control_state`).
//!
//! The Windows client is the side that enforces these states: `KmNpc::DoRun`
//! refuses every run, `KmNpc::OnRun` stands the actor mid-run,
//! `DoAttack`/`DoMagic`/`UseSkill` refuse while fainted or immune, and
//! `DoSit` refuses while fainted. Every
//! refusal is silent. This module keeps one local countdown in the walker
//! and applies those rules at the three choke points: `request_walk_path`
//! (all local DoRun callers), `walk_system` (OnRun), and `ws_send` (attack,
//! skill and sit commands).

use bevy::prelude::*;

use crate::{QueuedAction, Walker};

/// PreUpdate: rebase the countdown on the latest server projection and
/// resume a retained entity approach once the lock ends.
pub(crate) fn observe_control_state(
    timeline: Res<crate::clock::RenderTimeline>,
    mut walker: ResMut<Walker>,
) {
    let timers = crate::FBS_WORLD
        .lock()
        .unwrap()
        .as_ref()
        .map(|world| world.control)
        .unwrap_or_default();
    if released(&mut walker, timers, timeline.now_seconds()) {
        if let Some(target) = walker.pending_target {
            crate::request_walk_path(&mut walker, target);
        }
    }
}

/// Observe `timers` at `now`; true when this frame ended a movement or combat
/// action lock while an entity interaction (`m_Object`) is still pending
/// (`xlqy_movement::observe_control`).
fn released(walker: &mut Walker, timers: xlqy_core::ControlTimers, now: f64) -> bool {
    xlqy_movement::observe_control(walker, timers, now)
}

/// `KmNpc::OnRun` → `DoStand` when 定身/眩晕 is active. Returns whether a
/// local run was interrupted (`xlqy_movement::interrupt_run`).
#[cfg(test)]
pub(crate) fn interrupt_run(walker: &mut Walker) -> bool {
    let mut out = Vec::new();
    let interrupted = xlqy_movement::interrupt_run(walker, &mut out);
    crate::movement_sync::send_packets(out);
    interrupted
}

/// `DoAttack` / `DoMagic` / `KmSpc::UseSkill` (眩晕 or 免疫) and `DoSit`
/// (眩晕 only).
pub(crate) fn refuses_action(clock: &xlqy_core::ControlClock, action: &QueuedAction) -> bool {
    if clock.in_flight() && refused_in_flight(action) {
        return true;
    }
    match action {
        QueuedAction::Routed(verb, _, _) => {
            clock.combat_actions_locked()
                && matches!(verb.as_str(), "attack" | "cast" | "quickskill")
        }
        QueuedAction::Typed(command) => match command {
            xlqy_app::ClientCommand::Attack { .. }
            | xlqy_app::ClientCommand::ForcedAttack { .. }
            | xlqy_app::ClientCommand::UseSkill { .. } => clock.combat_actions_locked(),
            xlqy_app::ClientCommand::Sit => clock.actions_locked(),
            _ => false,
        },
        _ => false,
    }
}

/// NPC_JUMP: `DoAttack`/`DoMagic`/`DoSit` need Stand or Run and
/// `Equip.cpp:590` refuses item use while the owner is in the air.
fn refused_in_flight(action: &QueuedAction) -> bool {
    match action {
        QueuedAction::Routed(verb, _, _) => {
            matches!(verb.as_str(), "attack" | "cast" | "quickskill" | "quickitem")
        }
        QueuedAction::Typed(command) => matches!(
            command,
            xlqy_app::ClientCommand::Attack { .. }
                | xlqy_app::ClientCommand::ForcedAttack { .. }
                | xlqy_app::ClientCommand::UseSkill { .. }
                | xlqy_app::ClientCommand::UseBagItem { .. }
                | xlqy_app::ClientCommand::UseBagItems { .. }
                | xlqy_app::ClientCommand::UseQuickItem { .. }
                | xlqy_app::ClientCommand::Sit
        ),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
