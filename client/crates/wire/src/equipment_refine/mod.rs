//! 欧冶子 洗练 messages (`equipment_refine.fbs`) and the item progression
//! fields (`InlayStack`, `RefineLine`) of inventory items.
mod decode;
mod encode;

pub(crate) use decode::{decode, inlay_stacks, refine_lines};
pub(crate) use encode::command;

#[cfg(test)]
mod tests;
