//! Confirmed runtime edges, distinct from control receipts and login snapshots.
mod model;
mod projection;
mod update;
pub use model::{Decision, Notice, Observation, Source};
pub use projection::record;
pub use update::transition;
#[cfg(test)]
mod tests;
