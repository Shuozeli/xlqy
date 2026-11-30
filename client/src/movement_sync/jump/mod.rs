//! Owner and remote jumps (help.ini `Alt + 左键`, `KmNpc::DoJump`/`OnJump`).
//!
//! The pointer records the clicked ground cell; `walk_system` first calls
//! [`step`], which runs the source `DoJump` checks, sends `NM_SPC_JUMP`, then
//! advances the arc in 40 ms ticks with `NM_SPC_POS` checkpoints. Other
//! players' jumps arrive as `S2cPlayerJump` and replay in `RemoteMotions`
//! (`motion_frame`).

mod model;
mod step;
mod update;

pub(crate) use model::{draw_position, wants_jump, LocalJump};
pub(crate) use step::step;

#[cfg(test)]
mod tests;
