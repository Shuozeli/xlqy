//! Source DoRun destination handling: path requests, retargets and entity
//! approach completion.

use bevy::prelude::*;

use super::{finish_source_run, Walker};
use crate::runtime::inbox::FBS_WORLD;
use crate::{control_state, movement_sync, net, Actions};

pub(crate) fn request_walk_path(walker: &mut Walker, destination: Vec2) {
    // Source KmNpc::DoRun returns first thing while 定身/眩晕 is active.
    if control_state::refuses_run(walker) {
        return;
    }
    walker.last_navigation_request = Some(destination);
    if walker.server_motion.is_some() {
        // Source DoRun while already in NPC_RUN sends the new raw destination
        // immediately, but retains the current path until a nonterminal
        // waypoint. The server owns this assistant/script route and resolves
        // a changed destination at that boundary; keep sampling its Plan.
        let speed = movement_sync::local_run_speed(FBS_WORLD.lock().unwrap().as_ref());
        net::send_run(
            xlqy_core::source_coordinate(walker.pos.x),
            xlqy_core::source_coordinate(walker.pos.y),
            xlqy_core::source_coordinate(destination.x),
            xlqy_core::source_coordinate(destination.y),
            speed,
        );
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
        let speed = movement_sync::local_run_speed(FBS_WORLD.lock().unwrap().as_ref());
        net::send_run(
            xlqy_core::source_coordinate(walker.pos.x),
            xlqy_core::source_coordinate(walker.pos.y),
            xlqy_core::source_coordinate(destination.x),
            xlqy_core::source_coordinate(destination.y),
            speed,
        );
        if walker.target.is_none() {
            // Still in NPC_RUN, waiting at a waypoint for an outstanding
            // server FindPath reply (no local grid): re-request from here to
            // the newest destination (the older reply is then ignored as stale).
            walker.route_destination = Some(destination);
            walker.pending_source_destination = None;
            super::request_route(walker, destination);
        } else {
            defer_local_run_destination(walker, destination);
        }
        return;
    }
    // A new click supersedes the old Run. End it at the locally predicted point
    // before asking for a route from that same point. An entity click keeps no
    // Run alive to the next waypoint, so the server must learn that point.
    if walker.pending.is_some() {
        movement_sync::report_stop_point(walker);
    }
    finish_source_run(walker);
    walker.target = None;
    walker.waypoints.clear();
    walker.route_destination = Some(destination);
    walker.pending_source_destination = None;
    walker.path_waiting = true;
    if let Some((action, _, _)) = walker.pending.as_ref() {
        if let Some((x, y)) = movement_sync::source_path_interaction_approach(
            action,
            (walker.pos.x, walker.pos.y),
            (destination.x, destination.y),
        ) {
            // Already inside the action rectangle, or exactly on the source
            // cell boundary. Avoid a path request to the entity's occupied
            // point and let walk_system perform the final validated step.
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
    super::request_route(walker, destination);
}

/// A direct owner PlayerRun from the natural Assistant callback is the same
/// local DoRun destination update, without echoing a second C2s Run packet.
pub(crate) fn defer_local_run_destination(walker: &mut Walker, destination: Vec2) -> bool {
    if !walker.run_active || walker.server_motion.is_some() || walker.target.is_none() {
        return false;
    }
    walker.last_navigation_request = Some(destination);
    walker.pending_source_destination = walker
        .route_destination
        .is_none_or(|current| current.distance(destination) > 0.5)
        .then_some(destination);
    true
}

/// `ChangeState` out of NPC_RUN: an in-place action (attack, talk) ends the
/// current run at the reported stop point and drops any queued approach.
pub(crate) fn stop_for_action(walker: &mut Walker) {
    movement_sync::report_stop_point(walker);
    finish_source_run(walker);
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
pub(crate) fn interact_or_request_approach(
    walker: &mut Walker,
    actions: &mut Actions,
    action: &str,
    target_id: &str,
    target: Vec2,
) {
    if movement_sync::pending_action_in_range(
        action,
        movement_sync::reported_position(walker.pos),
        (target.x, target.y),
    ) {
        stop_for_action(walker);
        if action == "attack" && walker.control.actions_locked() {
            // Source DoAttack refuses while 眩晕 but m_Object survives, and
            // the AI loop attacks once the faint ends: keep the attack
            // pending; observe_control_state resumes it on release instead
            // of ws_send silently dropping it.
            walker.pending = Some((action.into(), target_id.into(), 0));
            walker.pending_target = Some(target);
            walker.pending_unrouted = false;
            return;
        }
        actions.push(action, target_id, 0);
        return;
    }
    walker.pending = Some((action.into(), target_id.into(), 0));
    walker.pending_target = Some(target);
    walker.pending_unrouted = false;
    request_walk_path(walker, target);
}
