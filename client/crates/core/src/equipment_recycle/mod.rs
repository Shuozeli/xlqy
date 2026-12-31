//! Batch equipment recycle view (`equipment_recycle.fbs`).
mod model;
mod projection;
mod update;

pub use model::{
    AutoRecycleSettings, EquipmentRecycleRequest, EquipmentRecycleSnapshot, EquipmentRecycleUiEvent,
    DEFAULT_AUTO_RECYCLE,
};
pub use projection::{class_rewards, view, EquipmentRecycleView};
pub use update::EquipmentRecycleState;
