//! Apply an authoritative path reply to the local walker
//! (`xlqy_movement::apply_path_reply`).

use xlqy_core::PathResponse;
use xlqy_movement::RouteWorld;

use super::transport::StoreWorld;
use super::{MapGrid, Walker};

/// Returns true when the reply turned into a retry path request (queued for
/// `resolve_route`).
pub(crate) fn apply_path_reply(walker: &mut Walker, grid: &MapGrid, reply: &PathResponse) -> bool {
    let mounted = StoreWorld.mounted();
    xlqy_movement::apply_path_reply(walker, grid, reply, mounted)
}
