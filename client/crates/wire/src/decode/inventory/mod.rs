//! Full baselines and ordered, atomic per-cell updates.
mod patch;
pub use patch::InventoryPatch;
pub(super) use patch::{decode, fault};
