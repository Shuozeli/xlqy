//! Source DoRun destination handling (`xlqy_movement`): path requests,
//! retargets and entity approach completion, sent over the game socket.

use bevy::prelude::*;

use super::transport::{run_context, send, send_packets};
use super::Walker;
use crate::Actions;

/// Source `KmNpc::DoRun` toward `destination` (a retarget while running
/// sends a new Run and keeps the path; it never stands).
pub(crate) fn request_walk_path(walker: &mut Walker, destination: Vec2) {
    let mut out = Vec::new();
    xlqy_movement::request_walk_path(walker, destination, run_context(), &mut out);
    send_packets(out);
}

/// A direct owner PlayerRun from the natural Assistant callback is the same
/// local DoRun destination update, without echoing a second C2s Run packet.
pub(crate) fn defer_local_run_destination(walker: &mut Walker, destination: Vec2) -> bool {
    xlqy_movement::defer_local_run_destination(walker, destination)
}

/// `ChangeState` out of NPC_RUN: an in-place action (attack, talk) ends the
/// current run at the reported stop point and drops any queued approach.
pub(crate) fn stop_for_action(walker: &mut Walker) {
    let mut out = Vec::new();
    xlqy_movement::stop_for_action(walker, &mut out);
    send_packets(out);
}

/// Apply an entity interaction at once inside its source rectangle, or keep
/// it pending on an approach route.
pub(crate) fn interact_or_request_approach(
    walker: &mut Walker,
    actions: &mut Actions,
    action: &str,
    target_id: &str,
    target: Vec2,
) {
    let mut out = Vec::new();
    xlqy_movement::interact_or_request_approach(
        walker,
        action,
        target_id,
        target,
        run_context(),
        &mut out,
    );
    send(out, |action, argument, index| actions.push(action, argument, index));
}
