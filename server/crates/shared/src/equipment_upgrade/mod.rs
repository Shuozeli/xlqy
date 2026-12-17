//! 欧冶子 one-step equipment upgrade messages (`equipment_upgrade.fbs`).
mod codec;
mod model;
pub(crate) use codec::{decode_c2s, decode_s2c, encode_c2s, encode_s2c};
pub use model::{
    EnhanceRow, EnhanceTable, EquipmentUpgradeAction, EquipmentUpgradeItem, EquipmentUpgradeMode,
    EquipmentUpgradePreview, EquipmentUpgradeReject, EquipmentUpgradeResult, EquipmentUpgradeStat,
    EquipmentUpgradeStatChange,
};

#[cfg(test)]
mod tests;
