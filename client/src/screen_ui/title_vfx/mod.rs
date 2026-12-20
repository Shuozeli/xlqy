//! XLQY 3.0 60fps Xianxia Title VFX Engine.
//!
//! Renders high-craft animated title crests, tier-distinct wing/scroll/mandala
//! finials, diagonal metallic sheen sweeps, 3D orbiting comet trails, rising
//! motif particles, foreshortened Tier 3/4 ground spirit formations, and
//! equip/switch fanfare bursts across BOTH:
//! - Live world-space overhead anchors (`egui::Order::Middle`, click-through)
//! - The interactive `称号图鉴` Live VFX Preview Stage (`titles_ui`).

pub mod art_atlas;
pub mod crest;
pub mod motif;
pub mod ornaments;
pub mod particles;
pub mod world_layer;

#[cfg(test)]
mod tests;

pub use crest::{paint_showcase_backdrop, paint_title_crest};
pub use motif::{classify_motif, palette_for, tier_badge};
#[allow(unused_imports)]
pub use world_layer::{
    draw_world_titles, draw_world_titles_with_mode, paint_burst, OverheadTitleAnchor, TitleBurst,
    TitleVfxRuntime,
};
