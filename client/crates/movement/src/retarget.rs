//! Source DoRun destination handling: path requests, retargets and entity
//! approach completion.

use glam::Vec2;
use xlqy_core::navigation::{pending_action_in_range, source_path_interaction_approach};

use crate::{
    finish_source_run, refuses_run, report_stop_point, reported_position, request_route,
    source_point, MoveCommand, Outbox, Walker,
};

/// What a DoRun reads from the world when it is issued.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunContext {
    /// The server's effective `m_Speed` a Run must claim.
    pub speed: u8,
    /// The character rides a mount (mounted FindPath).
    pub mounted: bool,
}

pub(crate) fn send_run(walker: &Walker, destination: Vec2, speed: u8, out: &mut Outbox) {
    let (x, y) = source_point(walker.pos);
    let (dest_x, dest_y) = source_point(destination);
    out.push(MoveCommand::Run {
        x,
        y,
        dest_x,
        dest_y,
        speed,
    });
}

/// Source `KmNpc::DoRun` toward `destination`.
pub fn request_walk_path(
    walker: &mut Walker,
    destination: Vec2,
    context: RunContext,
    out: &mut Outbox,
) {
    // Source KmNpc::DoRun returns first thing while 定身/眩晕 is active.
    if refuses_run(walker) {
        return;
    }
    walker.last_navigation_request = Some(destination);
    if walker.server_motion.is_some() {
        // Source DoRun while already in NPC_RUN sends the new raw destination
        // immediately, but retains the current path until a nonterminal
        // waypoint. The server owns this assistant/script route and resolves
        // a changed destination at that boundary; keep sampling its Plan.
        send_run(walker, destination, context.speed, out);
        return;
    }
    if walker.run_active
        && walker.pending.is_none()
        && (walker.target.is_some() || walker.path_waiting)
    {
        // A repeated ground DoRun changes m_DestX/Y but leaves m_Path intact.
        // The source server still receives a Run packet immediately. Source
        // KmNpc::DoRun only re-finds a path when not already in NPC_RUN, so
        // a retarget never passes through DoStand / a stand frame.
        send_run(walker, destination, context.speed, out);
        if walker.target.is_some() {
            let decision = walker.hold.retarget();
            walker.hold = decision.next;
            if decision.retry {
                crate::send_move_checkpoint(walker, out);
            }
        }
        if walker.target.is_none() {
            // Still in NPC_RUN, waiting at a waypoint for an outstanding
            // server FindPath reply (no local grid): re-request from here to
            // the newest destination (the older reply is then ignored as stale).
            walker.route_destination = Some(destination);
            walker.pending_source_destination = None;
            request_route(walker, destination, context.mounted);
        } else {
            defer_local_run_destination(walker, destination);
            walker.retarget_at_end = true;
        }
        return;
    }
    // A new click supersedes the old Run. End it at the locally predicted point
    // before asking for a route from that same point. An entity click keeps no
    // Run alive to the next waypoint, so the server must learn that point.
    if walker.pending.is_some() {
        report_stop_point(walker, out);
    }
    finish_source_run(walker, out);
    walker.target = None;
    walker.waypoints.clear();
    walker.route_destination = Some(destination);
    walker.pending_source_destination = None;
    walker.path_waiting = true;
    if let Some((action, _, _)) = walker.pending.as_ref() {
        if let Some((x, y)) = source_path_interaction_approach(
            action,
            (walker.pos.x, walker.pos.y),
            (destination.x, destination.y),
        ) {
            // Already inside the action rectangle, or exactly on the source
            // cell boundary. Avoid a path request to the entity's own
            // point and let the walk step perform the final validated step.
            walker.target = Some(Vec2::new(x, y));
            walker.path_waiting = false;
            return;
        }
    }
    if walker.last_map.is_empty() {
        walker.target = Some(destination);
        walker.path_waiting = false;
        return;
    }
    request_route(walker, destination, context.mounted);
}

/// A direct owner PlayerRun from the natural Assistant callback is the same
/// local DoRun destination update, without echoing a second C2s Run packet.
pub fn defer_local_run_destination(walker: &mut Walker, destination: Vec2) -> bool {
    if !walker.run_active || walker.server_motion.is_some() || walker.target.is_none() {
        return false;
    }
    walker.last_navigation_request = Some(destination);
    walker.retarget_at_end = false;
    walker.pending_source_destination = walker
        .route_destination
        .is_none_or(|current| current.distance(destination) > 0.5)
        .then_some(destination);
    true
}

/// `ChangeState` out of NPC_RUN: an in-place action (attack, talk) ends the
/// current run at the reported stop point and drops any queued approach.
pub fn stop_for_action(walker: &mut Walker, out: &mut Outbox) {
    report_stop_point(walker, out);
    finish_source_run(walker, out);
    walker.pending = None;
    walker.pending_target = None;
    walker.target = None;
    walker.waypoints.clear();
    walker.route_destination = None;
    walker.path_waiting = false;
}

/// Apply an entity interaction immediately when the player is already inside
/// the original source action rectangle; otherwise retain it as the pending
/// completion of an authoritative path. A zero-length approach must not wait
/// for a later Run/waypoint transition that will never occur.
pub fn interact_or_request_approach(
    walker: &mut Walker,
    action: &str,
    target_id: &str,
    target: Vec2,
    context: RunContext,
    out: &mut Outbox,
) {
    if pending_action_in_range(action, reported_position(walker.pos), (target.x, target.y)) {
        stop_for_action(walker, out);
        if action == "attack" && walker.control.combat_actions_locked() {
            // Source DoAttack refuses while 眩晕 or 免疫 but m_Object survives,
            // and the AI loop attacks once the lock ends: keep the attack
            // pending; the control observer resumes it on release instead
            // of the transport silently dropping it.
            walker.pending = Some((action.into(), target_id.into(), 0));
            walker.pending_target = Some(target);
            walker.pending_unrouted = false;
            return;
        }
        out.push(MoveCommand::Act {
            action: action.into(),
            argument: target_id.into(),
            index: 0,
        });
        return;
    }
    walker.pending = Some((action.into(), target_id.into(), 0));
    walker.pending_target = Some(target);
    walker.pending_unrouted = false;
    request_walk_path(walker, target, context, out);
}
