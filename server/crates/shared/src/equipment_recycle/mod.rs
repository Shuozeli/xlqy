//! Batch equipment recycle messages (`equipment_recycle.fbs`).
mod codec;
mod model;
pub(crate) use codec::{decode_c2s, decode_s2c, encode_c2s, encode_s2c};
pub use model::{AutoRecycleRequest, EquipmentRecycleAction, EquipmentRecycleState};
