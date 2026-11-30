//! Apply an authoritative path reply to the local walker through the shared
//! `xlqy_core::navigation::plan_path_reply` decision.

use bevy::prelude::*;
use xlqy_core::navigation::{plan_path_reply, PathReplyContext, PathReplyPlan};
use xlqy_core::PathResponse;

use super::{MapGrid, Walker};

/// Returns true when the reply turned into a retry path request (queued for
/// `resolve_route`).
pub(crate) fn apply_path_reply(walker: &mut Walker, grid: &MapGrid, reply: &PathResponse) -> bool {
    let pending = walker
        .pending
        .as_ref()
        .zip(walker.pending_target)
        .map(|((action, _, _), target)| (action.as_str(), (target.x, target.y)));
    let context = PathReplyContext {
        position: (walker.pos.x, walker.pos.y),
        route_destination: walker.route_destination.map(|point| (point.x, point.y)),
        pending,
        cell_size: (grid.cell_w, grid.cell_h),
    };
    let plan = plan_path_reply(reply, &context, |(x, y)| grid.is_blocked(x, y));
    let point = |(x, y): (f32, f32)| Vec2::new(x, y);
    match plan {
        PathReplyPlan::Stale => return false,
        PathReplyPlan::Follow { target, waypoints } => {
            walker.waypoints = waypoints.into_iter().map(point).collect();
            walker.target = Some(point(target));
        }
        PathReplyPlan::Retry(retry) => {
            let retry = point(retry);
            walker.waypoints.clear();
            walker.route_destination = Some(retry);
            walker.last_navigation_request = Some(retry);
            walker.path_waiting = true;
            super::request_route(walker, retry);
            return true;
        }
        PathReplyPlan::ApplyPendingHere => {
            // Let walk_system stop/finalize the Run and enqueue the typed
            // action through the same path as a moving approach.
            walker.waypoints.clear();
            walker.target = Some(walker.pos);
        }
        PathReplyPlan::InteractHere => {
            // Source DoRun -> DoWithObject: walk_system stops the Run at the
            // reported point and enqueues the typed action from there.
            walker.waypoints.clear();
            walker.target = Some(walker.pos);
            walker.pending_unrouted = true;
        }
        PathReplyPlan::GiveUp => {
            walker.waypoints.clear();
            walker.target = None;
            walker.route_destination = None;
            walker.pending = None;
            walker.pending_target = None;
        }
    }
    walker.path_waiting = false;
    false
}
