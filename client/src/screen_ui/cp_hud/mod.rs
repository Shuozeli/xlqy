//! 《魔域》-Style Main-HUD Combat Power Emblem & 4-Stage Equip Surge Celebration.

pub mod art;
pub mod change;
pub mod emblem;
pub mod glyphs;
pub mod surge;

#[cfg(test)]
mod tests;

pub use emblem::{draw_emblem, draw_revert_body_button};
pub use change::CpSurgeRuntime;
pub use surge::draw_surge_banner;
