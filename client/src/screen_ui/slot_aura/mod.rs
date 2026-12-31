//! XLQY 3.0 60fps Animated Chasing-Border Slot Glow (`绕框炫光 / 跑马流光边`).
//!
//! Brings classic MMO mythic/epic visual prestige (DNF 史诗/神话流光边, 传奇/仙侠
//! 极品装备旋光) to every equipment, pet, mount, bag, stall, trade, and storage
//! slot while keeping icons 100% legible and common items visually calm:
//! - `MythicPet`: twin prismatic rainbow-gold-magenta-cyan chasing comets + star glints
//! - `Divine`: twin molten imperial-gold chasing comets + 45° foil sheen sweep + gold embers
//! - `Immortal`: single sleek royal-violet chasing comet + soft amethyst rim glow
//! - `Treasure`: subtle calm sapphire breathing rim (no chasing clutter)

mod geometry;
mod grade;
mod render;
mod streams;
#[cfg(test)]
mod tests;

pub use grade::{classify_item_view, classify_v3_equip, classify_v3_stack, SlotAuraFlags, SlotAuraTier};
pub use render::{paint_slot_aura_back, paint_slot_aura_front};
