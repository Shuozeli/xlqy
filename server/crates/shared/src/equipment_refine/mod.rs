//! 欧冶子 洗练 messages (`equipment_refine.fbs`) and the per-item
//! progression wire fields (`InlayStack`, `RefineLine`).
mod codec;
mod model;
pub use codec::{build_inlay_stacks, build_refine_lines};
pub(crate) use codec::{
    build_item_progression, decode_c2s, decode_s2c, encode_c2s, encode_s2c, inlay_stacks_from_wire,
    refine_lines_from_wire,
};
pub use model::{EquipmentRefineAction, EquipmentRefineReject, EquipmentRefineState};

#[cfg(test)]
mod tests;
