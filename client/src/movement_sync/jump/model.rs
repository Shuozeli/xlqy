//! Owner flight state and the input/render/action policies around it.

use bevy::prelude::*;

use super::super::Walker;

/// The owner's `NPC_JUMP` flight (shared walker state).
pub(crate) use xlqy_movement::LocalJump;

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
