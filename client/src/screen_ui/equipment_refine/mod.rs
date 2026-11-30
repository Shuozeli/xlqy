//! 欧冶子 洗练 view (equipment progression v2), painted in the same source
//! `KmChoice` frame as the equipment upgrade window it replaces while open.
//!
//! Rows: the item, then per line slot the current line (with its 锁 box)
//! and the pending candidate, the stone cost, the pity counters and the
//! server message. Buttons: 洗练, 保留, 放弃, 返回.
mod view;

#[cfg(test)]
mod tests;

pub use view::draw;
