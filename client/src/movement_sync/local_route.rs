//! Test adapters over the shared owner route (`xlqy_movement` local source
//! `FindPath`, else a server path request): `walk_system` calls the shared
//! crate directly; these keep the Bevy route tests on the Bevy resources.

use xlqy_core::PathResponse;

use super::transport::{send_packets, StoreWorld};
use super::{MapGrid, Walker};

pub(crate) use xlqy_movement::RouteRequest;

/// The local reply for `request`, or `None` when this map has no grid.
pub(crate) fn local_reply(grid: &MapGrid, request: &RouteRequest) -> Option<PathResponse> {
    xlqy_movement::local_reply(grid, request)
}

/// Resolve the queued route before this frame's walk step.
pub(crate) fn resolve_route(walker: &mut Walker, grid: &MapGrid) {
    let mut out = Vec::new();
    xlqy_movement::resolve_route(walker, grid, &StoreWorld, &mut out);
    send_packets(out);
}
