//! Apply an authoritative (or local FindPath) path reply to the walker
//! through the shared `xlqy_core::navigation::plan_path_reply` decision.

use glam::Vec2;
use xlqy_core::navigation::{plan_path_reply, PathReplyContext, PathReplyPlan};
use xlqy_core::PathResponse;

use crate::{request_route, NavGrid, Walker};

/// Returns true when the reply turned into a retry path request (queued for
/// `resolve_route`). `mounted` is the world's mount state for that retry.
pub fn apply_path_reply(
    walker: &mut Walker,
    grid: &dyn NavGrid,
    reply: &PathResponse,
    mounted: bool,
) -> bool {
    let pending = walker
        .pending
        .as_ref()
        .zip(walker.pending_target)
        .map(|((action, _, _), target)| (action.as_str(), (target.x, target.y)));
    let context = PathReplyContext {
        position: (walker.pos.x, walker.pos.y),
        route_destination: walker.route_destination.map(|point| (point.x, point.y)),
        pending,
        cell_size: grid.cell_size(),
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
            request_route(walker, retry, mounted);
            return true;
        }
        PathReplyPlan::ApplyPendingHere => {
            // Let the walk step stop/finalize the Run and enqueue the typed
            // action through the same path as a moving approach.
            walker.waypoints.clear();
            walker.target = Some(walker.pos);
        }
        PathReplyPlan::InteractHere => {
            // Source DoRun -> DoWithObject: the walk step stops the Run at the
            // reported point and enqueues the typed action from there.
            walker.waypoints.clear();
            walker.target = Some(walker.pos);
            walker.pending_unrouted = true;
        }
        PathReplyPlan::GiveUp => {
            // No way at all to an open point at least two cells away: the
            // source stands silently; hosts tell the player instead. A push
            // into the wall the hero already touches (its end blocked, or
            // the next cell) is an answer, not an unreachable route.
            let (cell_w, cell_h) = grid.cell_size();
            let cell = |x: f32, y: f32| ((x / cell_w).floor() as i64, (y / cell_h).floor() as i64);
            let end = (reply.request_end.x as f32, reply.request_end.y as f32);
            let (from, to) = (cell(walker.pos.x, walker.pos.y), cell(end.0, end.1));
            let cells_away = (from.0 - to.0).abs().max((from.1 - to.1).abs());
            if cells_away >= 2 && !grid.is_blocked(end.0, end.1) {
                walker.route_unreachable = true;
            }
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

/// A held stick or a repeated click reports an unreachable route at most
/// this often.
pub const UNREACHABLE_NOTICE_MS: u64 = 2_000;

/// Whether the host should tell the player that the last route has no way
/// (`walker.route_unreachable`, cleared here), at most once per
/// `UNREACHABLE_NOTICE_MS` of the host clock `now_ms`.
pub fn take_route_unreachable(walker: &mut Walker, now_ms: u64) -> bool {
    if !std::mem::take(&mut walker.route_unreachable) {
        return false;
    }
    let due = walker
        .unreachable_reported_ms
        .is_none_or(|last| now_ms.saturating_sub(last) >= UNREACHABLE_NOTICE_MS);
    if due {
        walker.unreachable_reported_ms = Some(now_ms);
    }
    due
}
