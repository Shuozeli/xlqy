//! Alt+left-click jump (`KmNpc::DoJump` / `OnJump`, `NM_SPC_JUMP`).
//!
//! Pure source rules shared by the owner's prediction and the replay of other
//! players' jumps. The server repeats the distance/stamina checks, deducts
//! 体力 and enforces the cooldown; it never teleports the jumper.

mod flight;
mod model;
mod rules;

pub use flight::{JumpFlight, JumpTick, JUMP_FLIGHT_TICKS};
pub use model::{
    source_distance, JumpPose, JumpRefusal, JumpRequest, PlayerJump, JUMP_ACTION, JUMP_ARC,
    JUMP_ARC_UNIT, JUMP_CHECKPOINT_X, JUMP_CHECKPOINT_Y, JUMP_COOLDOWN_TICKS, JUMP_FRAMES,
    JUMP_FRAME_INTERVAL, JUMP_MAX_DISTANCE, SOURCE_TICKS_PER_SECOND,
};
pub(crate) use rules::can_land;
pub use rules::check_jump;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod map_tests;
