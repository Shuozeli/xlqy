//! Uncapped single-attribute gem inlay messages (`equipment_inlay.fbs`).
mod codec;
mod model;
pub(crate) use codec::{decode_c2s, decode_s2c, encode_c2s, encode_s2c};
pub use model::{
    EquipmentInlayAction, EquipmentInlayReject, EquipmentInlayRow, EquipmentInlayState,
};
