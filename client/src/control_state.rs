//! Owner 定身/眩晕 enforcement (see `xlqy_core::control_state`).
//!
//! The Windows client is the side that enforces both states: `KmNpc::DoRun`
//! refuses every run, `KmNpc::OnRun` stands the actor mid-run, and
//! `DoAttack`/`DoMagic`/`UseSkill`/`DoSit` refuse while fainted. Every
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

/// Observe `timers` at `now`; true when this frame ended a movement lock
/// while an entity interaction (`m_Object`) is still pending. The source AI
/// keeps retrying `DoRun(m_Object)` once per second, so the chase resumes.
fn released(walker: &mut Walker, timers: xlqy_core::ControlTimers, now: f64) -> bool {
    let was_locked = walker.control.movement_locked();
    walker.control.observe(timers, now);
    was_locked && !walker.control.movement_locked() && walker.pending.is_some()
}

/// `KmNpc::DoRun`: a rooted or fainted owner neither finds a path nor sends
/// a Run. The caller's request is dropped without any state change.
pub(crate) fn refuses_run(walker: &Walker) -> bool {
    // `DoRun` also returns while the owner is in NPC_JUMP.
    walker.control.movement_locked() || walker.control.in_flight()
}

/// `KmNpc::OnRun` → `DoStand` when 定身/眩晕 is active. Returns whether a
/// local run was interrupted. The pending entity interaction survives like
/// the source `m_Object`; the route itself is discarded, so a late path
/// reply for it is ignored.
pub(crate) fn interrupt_run(walker: &mut Walker) -> bool {
    if !walker.control.movement_locked() || walker.server_motion.is_some() {
        return false;
    }
    let active = walker.run_active || walker.target.is_some() || walker.path_waiting;
    if !active {
        return false;
    }
    crate::finish_source_run(walker);
    walker.target = None;
    walker.waypoints.clear();
    walker.route_destination = None;
    walker.pending_source_destination = None;
    walker.path_waiting = false;
    walker.run_active = false;
    walker.moving = false;
    true
}

/// `DoAttack` / `DoMagic` / `KmSpc::UseSkill` / `DoSit` while 眩晕.
pub(crate) fn refuses_action(clock: &xlqy_core::ControlClock, action: &QueuedAction) -> bool {
    if clock.in_flight() && refused_in_flight(action) {
        return true;
    }
    if !clock.actions_locked() {
        return false;
    }
    match action {
        QueuedAction::Routed(verb, _, _) => {
            matches!(verb.as_str(), "attack" | "cast" | "quickskill")
        }
        QueuedAction::Typed(command) => matches!(
            command,
            xlqy_app::ClientCommand::Attack { .. }
                | xlqy_app::ClientCommand::ForcedAttack { .. }
                | xlqy_app::ClientCommand::UseSkill { .. }
                | xlqy_app::ClientCommand::Sit
        ),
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
                | xlqy_app::ClientCommand::UseQuickItem { .. }
                | xlqy_app::ClientCommand::Sit
        ),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
