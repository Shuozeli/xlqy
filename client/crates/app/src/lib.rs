//! Platform-independent XLQY client application state machine.
//!
//! This crate owns client state, typed commands, events, effects, and update
//! orchestration. It deliberately has no Bevy, browser, JSON, or
//! FlatBuffers dependency.

pub mod assistant_statistics;
pub mod client;
pub mod command;
pub mod companions;
pub mod session;

pub use client::*;
pub use command::*;
pub use session::*;
