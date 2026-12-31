//! What a title looks like, shared with the desktop
//! (`client/src/overhead_titles`).

#[path = "../../../src/overhead_titles/atlas.rs"]
mod atlas;
#[path = "../../../src/overhead_titles/effects.rs"]
pub mod effects;
#[path = "../../../src/overhead_titles/motif.rs"]
mod motif;

pub use atlas::{shader_mode_for_title, title_atlas_cell_uv, TITLES_SDF_PNG};
pub use motif::{classify_motif, TitleMotif};
