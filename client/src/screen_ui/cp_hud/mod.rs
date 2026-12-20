//! 《魔域》-Style Main-HUD Combat Power Emblem & 4-Stage Equip Surge Celebration.

pub mod art;
pub mod emblem;
pub mod surge;

#[cfg(test)]
mod tests;

pub use emblem::draw_emblem;
pub use surge::{draw_surge_banner, CpSurgeRuntime};
