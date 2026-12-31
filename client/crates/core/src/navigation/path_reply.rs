//! Source `KmMapPath` reply handling for a local DoRun destination.

use super::{
    distance, pending_action_in_range, source_interaction_retry_candidates,
    source_path_interaction_approach, source_unrouted_action_in_reach, NavPoint,
};
use crate::{source_coordinate, PathResponse};

/// The route state a path reply is judged against.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathReplyContext<'a> {
    pub position: NavPoint,
    /// The destination the current request was sent for.
    pub route_destination: Option<NavPoint>,
    /// Pending entity action and the entity's original position.
    pub pending: Option<(&'a str, NavPoint)>,
    /// Source path cell size (64 x 32).
    pub cell_size: NavPoint,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PathReplyPlan {
    /// A late reply for an older request: ignore it.
    Stale,
    /// Walk to `target`, then the remaining `waypoints` in order.
    Follow {
        target: NavPoint,
        waypoints: Vec<NavPoint>,
    },
    /// The NPC stands on a cell that terrain blocks, and the route to it ended
    /// outside talk range: request a path to this reachable talk-range cell
    /// centre instead.
    Retry(NavPoint),
    /// Already inside the pending action's rectangle: complete it here.
    ApplyPendingHere,
    /// Source `DoRun` found no path while an object is selected: send the
    /// pending action from here (`DoWithObject`) even outside the strict
    /// approach box; the server still validates it.
    InteractHere,
    /// No usable route: drop the destination and the pending action.
    GiveUp,
}

fn source_point(point: NavPoint) -> NavPoint {
    (
        f32::from(source_coordinate(point.0)),
        f32::from(source_coordinate(point.1)),
    )
}

fn squared(a: NavPoint, b: NavPoint) -> f32 {
    let (dx, dy) = (a.0 - b.0, a.1 - b.1);
    dx * dx + dy * dy
}

/// Decide what a path reply means. `is_blocked` is the live obstacle grid.
pub fn plan_path_reply(
    reply: &PathResponse,
    context: &PathReplyContext<'_>,
    is_blocked: impl Fn(NavPoint) -> bool,
) -> PathReplyPlan {
    let requested = (reply.request_end.x as f32, reply.request_end.y as f32);
    if context.route_destination.map(source_point) != Some(requested) {
        return PathReplyPlan::Stale;
    }
    let position = context.position;
    let mut waypoints: Vec<NavPoint> = reply
        .waypoints
        .iter()
        .map(|point| (point.x as f32, point.y as f32))
        .filter(|point| distance(*point, position) > 0.5)
        .collect();

    // KmMapPath stops at the closest reachable 64x32 cell centre when an
    // entity's requested point is blocked. That centre can be exactly on an
    // action's strict boundary; take one validated unit further inside.
    if let Some((action, target)) = context.pending {
        let route_end = waypoints
            .last()
            .copied()
            .unwrap_or((reply.effective_end.x as f32, reply.effective_end.y as f32));
        if let Some(approach) = source_path_interaction_approach(action, route_end, target) {
            if distance(approach, route_end) > 0.5 && !is_blocked(approach) {
                waypoints.push(approach);
            }
        }
    }
    if !waypoints.is_empty() {
        let target = waypoints.remove(0);
        return PathReplyPlan::Follow { target, waypoints };
    }
    let Some((action, target)) = context.pending else {
        return PathReplyPlan::GiveUp;
    };
    if pending_action_in_range(action, position, target) {
        return PathReplyPlan::ApplyPendingHere;
    }
    // A Run interrupted between cell centres can leave the actor in the cell
    // next to a target on blocked terrain yet outside the strict rectangle, and
    // no route enters that cell. The source actor would stand on its own cell
    // centre; the actor is already in that cell, so approaching from there
    // crosses no obstacle.
    if context.cell_size.0 > 0.0 && context.cell_size.1 > 0.0 {
        let own_centre = (
            (position.0 / context.cell_size.0).floor() * context.cell_size.0
                + context.cell_size.0 / 2.0,
            (position.1 / context.cell_size.1).floor() * context.cell_size.1
                + context.cell_size.1 / 2.0,
        );
        if let Some(approach) = source_path_interaction_approach(action, own_centre, target) {
            if distance(approach, position) > 0.5 && !is_blocked(approach) {
                return PathReplyPlan::Follow {
                    target: approach,
                    waypoints: Vec::new(),
                };
            }
        }
    }
    if source_unrouted_action_in_reach(action, position, target) {
        return PathReplyPlan::InteractHere;
    }
    source_interaction_retry_candidates(action, target, context.cell_size)
        .into_iter()
        .filter(|candidate| {
            distance(*candidate, position) > 0.5
                && context
                    .route_destination
                    .is_none_or(|requested| distance(*candidate, requested) > 0.5)
                && !is_blocked(*candidate)
        })
        .min_by(|left, right| squared(*left, position).total_cmp(&squared(*right, position)))
        .map_or(PathReplyPlan::GiveUp, PathReplyPlan::Retry)
}
