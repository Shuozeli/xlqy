//! Registers local owner movement in the world frame's Movement set.

use bevy::prelude::*;

use super::{camera_system, walk_system, MapGrid, Walker};
use crate::game_render::WorldFrameSet;

/// `walk_system` then `camera_system`, both in `WorldFrameSet::Movement`.
/// `register_client_systems` orders the main chain around this set
/// (`ui_state_system` before it, `floater_age` after it), which reproduces the
/// former in-chain position exactly; the schedule snapshot pins it.
pub(crate) struct MovementPlugin;

impl Plugin for MovementPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Walker>()
            .init_resource::<MapGrid>()
            .add_systems(
                Update,
                (walk_system, camera_system)
                    .chain()
                    .in_set(WorldFrameSet::Movement),
            );
    }
}
