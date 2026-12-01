//! Owner routes found on the client, as the original client does.
//!
//! Source `KmNpc::DoRun` calls `KmMapPath::FindPath` synchronously and starts
//! running at once; the server only validates the Run and its checkpoints
//! (a rejected step snaps the walker back through `MoveResult`). A route
//! request is queued here and resolved at the start of this frame's walk
//! step, so the first step is taken in the same frame as the click. Without
//! a static grid for the current map (an older package) the request goes to
//! the server and the walker holds until it answers.

use glam::Vec2;
use xlqy_core::navigation::source_path::{local_path_response, SourceOccupancy};
use xlqy_core::PathResponse;

use crate::{apply_path_reply, MoveCommand, NavGrid, Outbox, RouteWorld, Walker};

/// A pending FindPath from the walker's position at request time.
#[derive(Clone, Debug, PartialEq)]
pub struct RouteRequest {
    pub map: String,
    pub start: Vec2,
    pub end: Vec2,
    pub mounted: bool,
}

/// Local Retry plans chained before the rest goes to the server; each one
/// moves toward a different talk-range cell, so a short chain suffices.
const MAX_LOCAL_RESOLUTIONS: usize = 4;

/// Queue a route from the walker's current point to `destination`.
pub fn request_route(walker: &mut Walker, destination: Vec2, mounted: bool) {
    walker.route_request = Some(RouteRequest {
        map: walker.last_map.clone(),
        start: walker.pos,
        end: destination,
        mounted,
    });
}

/// The local reply for `request`, or `None` when this map has no grid.
pub fn local_reply(
    grid: &dyn NavGrid,
    request: &RouteRequest,
    occupancy: &SourceOccupancy,
) -> Option<PathResponse> {
    let obstacles = grid.obstacles()?;
    let base_map = request.map.split('@').next().unwrap_or_default();
    if grid.loaded_for().is_empty() || grid.loaded_for() != base_map {
        return None;
    }
    let point = |value: Vec2| {
        (
            xlqy_core::source_coordinate(value.x),
            xlqy_core::source_coordinate(value.y),
        )
    };
    let occupancy = if request.mounted {
        &SourceOccupancy::default()
    } else {
        occupancy
    };
    Some(local_path_response(
        obstacles,
        point(request.start),
        point(request.end),
        request.mounted,
        occupancy,
    ))
}

fn ask_server(request: RouteRequest, out: &mut Outbox) {
    out.push(MoveCommand::RequestPath {
        map: request.map,
        start: request.start,
        end: request.end,
        mounted: request.mounted,
    });
}

/// Resolve the queued route before this frame's walk step.
pub fn resolve_route(
    walker: &mut Walker,
    grid: &dyn NavGrid,
    world: &dyn RouteWorld,
    out: &mut Outbox,
) {
    if walker.route_request.is_none() {
        return;
    }
    let occupancy = world.occupancy();
    for _ in 0..MAX_LOCAL_RESOLUTIONS {
        let Some(request) = walker.route_request.take() else {
            return;
        };
        let Some(reply) = local_reply(grid, &request, &occupancy) else {
            ask_server(request, out);
            return;
        };
        apply_path_reply(walker, grid, &reply, world.mounted());
    }
    if let Some(request) = walker.route_request.take() {
        ask_server(request, out);
    }
}
