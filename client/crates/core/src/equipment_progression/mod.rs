//! Equipment progression v2 values carried on item instances (2026-11-19 /
//! 2026-11-21): uncapped stackable gem inlays and 洗练 lines.
//! Decoded from the `common.fbs` `InlayStack` / `RefineLine` tables.
mod model;
#[cfg(test)]
mod tests;

pub use model::{InlayStack, InlayStat, RefineLine, RefineStat, RefineTier};
