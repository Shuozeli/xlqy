//! Source-compatible 仙侣助手 domain.
//!
//! This module owns pure configuration, runtime state, target selection and
//! projections. Platform adapters execute returned actions; no network or UI
//! dependency enters the domain.

pub mod basic;
pub mod chat;
mod decision;
pub mod escape;
pub mod filters;
pub mod items;
pub mod lifecycle;
pub mod medicine;
pub mod meditation;
mod model;
mod observation;
mod projection;
pub mod protection;
pub mod runtime_text;
mod quick_slots;
pub mod statistics;
mod target;
pub mod tasks;
pub mod window;
pub const CONFIG_SCHEMA_VERSION: u32 = 13;

pub use decision::*;
pub use model::*;
pub use observation::*;
pub use projection::*;
pub use quick_slots::*;
pub use target::*;

#[cfg(test)]
mod tests;
