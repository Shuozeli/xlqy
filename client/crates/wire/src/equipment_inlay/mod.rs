//! Uncapped single-attribute gem inlay messages (`equipment_inlay.fbs`).
mod decode;
mod encode;

pub(crate) use decode::decode;
pub(crate) use encode::command;
