//! Owner 定身/眩晕 enforcement on the walker (see `xlqy_core::control_state`).
//!
//! The Windows client is the side that enforces both states: `KmNpc::DoRun`
//! refuses every run and `KmNpc::OnRun` stands the actor mid-run. Every
//! refusal is silent.

use crate::{finish_source_run, Outbox, Walker};

/// Observe `timers` at `now`; true when this frame ended a movement lock
/// while an entity interaction (`m_Object`) is still pending. The source AI
/// keeps retrying `DoRun(m_Object)` once per second, so the chase resumes.
pub fn observe_control(walker: &mut Walker, timers: xlqy_core::ControlTimers, now: f64) -> bool {
    let was_locked = walker.control.movement_locked();
    walker.control.observe(timers, now);
    was_locked && !walker.control.movement_locked() && walker.pending.is_some()
}

/// `KmNpc::DoRun`: a rooted or fainted owner neither finds a path nor sends
/// a Run. The caller's request is dropped without any state change.
pub fn refuses_run(walker: &Walker) -> bool {
    // `DoRun` also returns while the owner is in NPC_JUMP.
    walker.control.movement_locked() || walker.control.in_flight()
}

/// `KmNpc::OnRun` → `DoStand` when 定身/眩晕 is active. Returns whether a
/// local run was interrupted. The pending entity interaction survives like
/// the source `m_Object`; the route itself is discarded, so a late path
/// reply for it is ignored.
pub fn interrupt_run(walker: &mut Walker, out: &mut Outbox) -> bool {
    if !walker.control.movement_locked() || walker.server_motion.is_some() {
        return false;
    }
    let active = walker.run_active || walker.target.is_some() || walker.path_waiting;
    if !active {
        return false;
    }
    finish_source_run(walker, out);
    walker.target = None;
    walker.waypoints.clear();
    walker.route_destination = None;
    walker.pending_source_destination = None;
    walker.path_waiting = false;
    walker.run_active = false;
    walker.moving = false;
    true
}
