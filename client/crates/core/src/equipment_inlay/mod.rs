//! Uncapped single-attribute gem inlay view (`equipment_inlay.fbs`).
mod model;
mod projection;
mod update;

pub use model::{
    EquipmentInlayReject, EquipmentInlayRequest, EquipmentInlayRowSnapshot,
    EquipmentInlaySnapshot, EquipmentInlayUiEvent,
};
pub use projection::{view, EquipmentInlayRowView, EquipmentInlayView};
pub use update::{close_with_life_skill, EquipmentInlayState};
