use crate::movement_sync::Walker;
use bevy::prelude::Vec2;
use xlqy_core::WorldSnapshot;

/// Placement baselines are distinct from ordinary business snapshots.
pub(super) fn apply(world: &WorldSnapshot, revision: u64, walker: &mut Walker) {
    if world.char.name.is_empty() {
        return;
    }
    if crate::movement_sync::should_apply_world_snapshot(
        walker.have_pos,
        &walker.last_map,
        &world.char.map,
        walker.applied_placement_revision,
        revision,
    ) {
        let server = Vec2::new(world.char.x as f32, world.char.y as f32);
        walker.pos = server;
        walker.prev_tick_pos = server;
        walker.tick_interpolating = false;
        walker.smooth_camera_ready = false;
        if let Some(direction) = world.char.direction.filter(|direction| *direction <= 7) {
            walker.facing = crate::movement_sync::source_direction_vector(direction);
        }
        walker.have_pos = true;
        walker.target = None;
        walker.waypoints.clear();
        walker.route_destination = None;
        walker.pending_source_destination = None;
        walker.path_waiting = false;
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
}
