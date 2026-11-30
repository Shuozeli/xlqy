//! Owner routes found on the client, as the original client does.
//!
//! Source `KmNpc::DoRun` calls `KmMapPath::FindPath` synchronously and starts
//! running at once; the server only validates the Run and its checkpoints
//! (a rejected step snaps the walker back through `MoveResult`). A route
//! request is queued here and resolved at the start of this frame's walk
//! step, so the first step is taken in the same frame as the click. Without
//! a static grid for the current map (an older package) the request goes to
//! the server over the game socket and the walker holds until it answers.

use bevy::prelude::*;
use xlqy_core::navigation::source_path::{local_path_response, SourceOccupancy};
use xlqy_core::{PathResponse, WorldSnapshot};

use super::{apply_path_reply, MapGrid, Walker};
use crate::net;
use crate::runtime::inbox::FBS_WORLD;

/// A pending FindPath from the walker's position at request time.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RouteRequest {
    pub(crate) map: String,
    pub(crate) start: Vec2,
    pub(crate) end: Vec2,
    pub(crate) mounted: bool,
}

/// Local Retry plans chained before the rest goes to the server; each one
/// moves toward a different talk-range cell, so a short chain suffices.
const MAX_LOCAL_RESOLUTIONS: usize = 4;

/// Queue a route from the walker's current point to `destination`.
pub(crate) fn request_route(walker: &mut Walker, destination: Vec2) {
    let mounted = FBS_WORLD
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|world| world.char.mount);
    walker.route_request = Some(RouteRequest {
        map: walker.last_map.clone(),
        start: walker.pos,
        end: destination,
        mounted,
    });
}

/// Source `KmNpc::SetObst(NPC_OBST)`: standing actors visible on this map
/// occupy their cell for an on-foot route (the server applies the same rule
/// to its own copy of the actors).
pub(crate) fn occupancy(world: &WorldSnapshot) -> SourceOccupancy {
    let mut occupancy = SourceOccupancy::default();
    for entity in &world.entities {
        let standing = match entity.kind.as_str() {
            "npc" | "enemy" | "pet" | "summon" => entity.state == 1,
            "player" => matches!(entity.state, 1 | 4),
            _ => false,
        };
        if let (true, Ok(x), Ok(y)) = (standing, u16::try_from(entity.x), u16::try_from(entity.y)) {
            occupancy.mark(x, y);
        }
    }
    occupancy
}

/// The local reply for `request`, or `None` when this map has no grid.
pub(crate) fn local_reply(
    grid: &MapGrid,
    request: &RouteRequest,
    occupancy: &SourceOccupancy,
) -> Option<PathResponse> {
    let obstacles = grid.obstacles.as_ref()?;
    let base_map = request.map.split('@').next().unwrap_or_default();
    if grid.loaded_for.is_empty() || grid.loaded_for != base_map {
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

/// Resolve the queued route before this frame's walk step.
pub(crate) fn resolve_route(walker: &mut Walker, grid: &MapGrid) {
    if walker.route_request.is_none() {
        return;
    }
    let occupancy = FBS_WORLD
        .lock()
        .unwrap()
        .as_ref()
        .map(occupancy)
        .unwrap_or_default();
    for _ in 0..MAX_LOCAL_RESOLUTIONS {
        let Some(request) = walker.route_request.take() else {
            return;
        };
        let Some(reply) = local_reply(grid, &request, &occupancy) else {
            net::fetch_path(&request.map, request.start, request.end, request.mounted);
            return;
        };
        apply_path_reply(walker, grid, &reply);
    }
    if let Some(request) = walker.route_request.take() {
        net::fetch_path(&request.map, request.start, request.end, request.mounted);
    }
}
