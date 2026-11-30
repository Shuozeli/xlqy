//! Original Assistant.dfm selects F1..F10, not skill catalogue entries.
mod event;
mod model;
mod projection;

pub use event::*;
pub use model::*;
pub use projection::*;

#[cfg(test)]
mod tests;
