//! Sans-IO driver of one web game session.
//!
//! The page owns the WebSocket and the clock. It forwards socket events and
//! time here, drains outgoing frames and transport actions, and renders
//! [`crate::projection::AppView`]. All game rules live in the shared crates.

mod catalogue;
mod effects;
mod event;
mod game_events;
mod model;
mod pregame;
mod pk;
mod receive;

pub use event::{GameEvent, TransportAction, WebUiEvent};
pub use model::{WebClient, PING_INTERVAL_MS};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod assistant_resume_tests;
#[cfg(test)]
mod envelope_tests;
#[cfg(test)]
mod pk_tests;
#[cfg(test)]
mod pregame_tests;
