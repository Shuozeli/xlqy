//! Batch equipment recycle messages (`equipment_recycle.fbs`).
mod decode;
mod encode;

pub(crate) use decode::decode;
pub(crate) use encode::command;
