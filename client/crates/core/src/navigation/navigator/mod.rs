//! Sans-IO local route follower for clients without a Bevy world.
//!
//! The text web client chooses a destination from a list; the navigator asks
//! for the authoritative source path, walks it in whole 40 ms ticks with the
//! confirmation leash, reports every reached waypoint, stands at the end and
//! completes a pending NPC interaction inside its source action rectangle —
//! the same rules and packets as the graphical client's 寻路.

mod model;
mod reply;
mod walk;

pub use model::{NavCommand, NavFailure, NavPhase, Navigator, PendingAction};

#[cfg(test)]
mod tests;
