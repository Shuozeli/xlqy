//! Authoritative placement baselines (first world, EnterMap, teleport).

use glam::Vec2;
use xlqy_core::navigation::should_apply_world_snapshot;
use xlqy_core::WorldSnapshot;

use crate::{source_direction_vector, Walker};

/// Adopt `world`'s character placement when it is a new baseline (`revision`
/// changed, another map, or no position yet): the whole route and
/// interaction lifecycle ends at the server's point. Ordinary business
/// snapshots keep the same revision and never move the walker back. Returns
/// whether the placement was applied.
pub fn apply_placement(walker: &mut Walker, world: &WorldSnapshot, revision: u64) -> bool {
    if world.char.name.is_empty() {
        return false;
    }
    let applied = should_apply_world_snapshot(
        walker.have_pos,
        &walker.last_map,
        &world.char.map,
        walker.applied_placement_revision,
        revision,
    );
    if applied {
        let server = Vec2::new(world.char.x as f32, world.char.y as f32);
        walker.pos = server;
        walker.prev_tick_pos = server;
        walker.tick_interpolating = false;
        if let Some(direction) = world.char.direction.filter(|direction| *direction <= 7) {
            walker.facing = source_direction_vector(direction);
        }
        walker.have_pos = true;
        walker.target = None;
        walker.waypoints.clear();
        walker.route_destination = None;
        walker.pending_source_destination = None;
        walker.retarget_at_end = false;
        walker.last_navigation_request = None;
        walker.cancel_jump();
        walker.path_waiting = false;
        walker.route_request = None;
        walker.pending_unrouted = false;
        walker.hold = Default::default();
        walker.pending = None;
        walker.pending_target = None;
        walker.last_sent = server;
        walker.run_active = false;
        walker.moving = false;
        walker.server_motion = None;
        walker.checkpoint_elapsed = 0.0;
        walker.last_server = server;
        walker.applied_placement_revision = revision;
    }
    walker.last_map = world.char.map.clone();
    applied
}
