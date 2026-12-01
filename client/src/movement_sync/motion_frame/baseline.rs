use crate::movement_sync::Walker;
use xlqy_core::WorldSnapshot;

/// Placement baselines are distinct from ordinary business snapshots
/// (`xlqy_movement::apply_placement`).
pub(super) fn apply(world: &WorldSnapshot, revision: u64, walker: &mut Walker) {
    if xlqy_movement::apply_placement(walker, world, revision) {
        walker.smooth_camera_ready = false;
    }
}
