//! The desktop's `movement_sync::jump` without its Bevy system; the frame step
//! is `world_click::step_jump`.

pub(crate) use xlqy_movement::LocalJump;

#[path = "../../../src/movement_sync/jump/update.rs"]
pub(crate) mod update;
