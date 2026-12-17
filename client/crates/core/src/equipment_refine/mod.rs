//! 欧冶子 洗练 view (equipment progression v2, `equipment_refine.fbs`).
//!
//! Opened from the 欧冶子 equipment window. Every value is server-authored:
//! the client keeps the last `S2cEquipmentRefineState`, the lock mask the
//! player picked and whether an action is in flight, and asks for a fresh
//! state when the inventory changes.
mod model;
mod projection;
#[cfg(test)]
mod tests;
mod update;

pub use model::{
    EquipmentRefineReject, EquipmentRefineRequest, EquipmentRefineSnapshot,
    EquipmentRefineUiEvent,
};
pub use projection::{roll_blocked, view, EquipmentRefineRow, EquipmentRefineView};
pub use update::EquipmentRefineState;
