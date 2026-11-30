//! 欧冶子 upgrade window messages (`equipment_upgrade.fbs`).
mod decode;
mod encode;

pub(crate) use decode::decode;
pub(crate) use encode::command;

#[cfg(test)]
mod tests;
