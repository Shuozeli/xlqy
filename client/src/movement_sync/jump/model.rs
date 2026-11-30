//! Owner flight state and the input/render/action policies around it.

use bevy::prelude::*;
use xlqy_core::jump::JumpFlight;

use super::super::Walker;

/// The owner's `NPC_JUMP` flight. `applied` is the position this module
/// last wrote: anything else moving the walker (a rejected checkpoint, a
/// teleport or a resync) ends the flight where it was put.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LocalJump {
    pub(crate) flight: JumpFlight,
    pub(crate) tick_carry: f32,
    pub(crate) applied: Vec2,
}

/// `GetKeyState(VK_MENU)` after the `VK_CONTROL` force-attack branch.
pub(crate) fn wants_jump(keys: &ButtonInput<KeyCode>) -> bool {
    let held = |left, right| keys.pressed(left) || keys.pressed(right);
    held(KeyCode::AltLeft, KeyCode::AltRight) && !held(KeyCode::ControlLeft, KeyCode::ControlRight)
}

/// Where the hero sprite is drawn: lifted by `m_Z` while in the air. The
/// walker position itself (camera, depth, checkpoints) stays on the ground.
pub(crate) fn draw_position(walker: &Walker) -> Vec2 {
    let lift = walker.jump.map_or(0, |jump| jump.flight.z());
    Vec2::new(walker.pos.x, walker.pos.y - lift as f32)
}
