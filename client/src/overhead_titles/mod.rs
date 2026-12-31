//! The titles above actors' heads, as the world renderer and the screen UI
//! share them: the renderer publishes where each title is this frame and may
//! draw its lettering with a shader; the screen UI paints the rest (ground
//! aura, sparks, the lettering of a title that has no baked art).

use bevy::prelude::Resource;

mod atlas;
pub mod effects;
mod motif;

pub use atlas::{shader_mode_for_title, title_atlas_cell_uv, TITLES_SDF_PNG};
pub use motif::{classify_motif, TitleMotif};

/// This frame's overhead titles, written by the world renderer.
#[derive(Resource, Default)]
pub struct OverheadTitles {
    pub anchors: Vec<OverheadTitleAnchor>,
    /// The renderer's shader draws the lettering of every title with baked
    /// art, so the screen UI must not draw it a second time.
    pub lettering_on_gpu: bool,
}

/// World-projected anchor published each frame by `game_render::actors` for
/// every visible player bearing an active title.
#[derive(Clone, Debug, PartialEq)]
pub struct OverheadTitleAnchor {
    pub actor_id: String,
    pub title: String,
    pub tier: u8,
    /// Center of the overhead title crest in 800×600 source logical coords.
    pub head_logical: [f32; 2],
    /// Ground foot position in 800×600 source logical coords (for Tier 3/4 aura).
    pub foot_logical: [f32; 2],
    pub is_local: bool,
    pub on_sale: bool,
}

#[cfg(test)]
mod tests;
