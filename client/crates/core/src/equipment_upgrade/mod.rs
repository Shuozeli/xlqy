//! 欧冶子 one-step equipment upgrade window (升级装备 preview and confirm).
//!
//! The server opens the window with a preview for the item in the
//! 生活技能/合成 slot; every value shown is server-authored. The client only
//! tracks whether the window is open, whether a confirm is in flight, and
//! whether an inventory change needs a fresh preview.
mod event;
mod model;
mod projection;
#[cfg(test)]
mod tests;
mod update;

pub use event::EquipmentUpgradeUiEvent;
pub use model::{
    EnhanceRow, EnhanceTable, EquipmentUpgradeItem, EquipmentUpgradeMode, EquipmentUpgradePreview,
    EquipmentUpgradeReject, EquipmentUpgradeReply, EquipmentUpgradeRequest, EquipmentUpgradeResult,
    EquipmentUpgradeStat, EquipmentUpgradeStatChange, EquipmentUpgradeState,
};
pub use projection::{cost_lines, view, EquipmentUpgradeStatRow, EquipmentUpgradeView};
