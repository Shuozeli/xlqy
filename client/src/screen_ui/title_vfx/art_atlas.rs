//! Embedded Calligraphy Art-Text & SDF Atlas registry for XLQY 3.0 Titles.
//!
//! Backed by SIL OFL 1.1 NotoSerifSC Heavy carved calligraphy atlases baked by
//! `tools/bake_v3_art_atlases.py`:
//! - `art/titles_art_atlas.png` (1024x1152 RGBA): pre-shaded 3D metallic
//!   calligraphy strips for `称号图鉴` Live Stage & software snapshot tests.
//! - `overhead_titles/art/titles_sdf_atlas.png`: the same cells as distance
//!   fields for the world renderer's shader (`game_render::title_shader`).

use bevy_egui::egui::{self, ColorImage, Pos2, Rect, TextureHandle, TextureOptions};

use crate::overhead_titles::title_atlas_cell_uv;

pub const TITLES_ART_PNG: &[u8] = include_bytes!("art/titles_art_atlas.png");

/// Convenience `egui::Rect` UV coordinates for a baked title strip.
pub fn title_egui_uv(title: &str) -> Option<Rect> {
    let [u0, v0, du, dv] = title_atlas_cell_uv(title)?;
    Some(Rect::from_min_max(Pos2::new(u0, v0), Pos2::new(u0 + du, v0 + dv)))
}

/// Lazily decode and cache `titles_art_atlas.png` on `ctx` (works identically in
/// Desktop Native, Web WASM, and `EguiSoftwareRenderer` snapshot tests).
pub fn egui_art_atlas(ctx: &egui::Context) -> Option<TextureHandle> {
    let id = egui::Id::new("xlqy.v3.titles_art_atlas.tex");
    if let Some(tex) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(tex);
    }
    let decoded = image::load_from_memory_with_format(TITLES_ART_PNG, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let (w, h) = decoded.dimensions();
    let ci = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], decoded.as_raw());
    let tex = ctx.load_texture("xlqy-v3-titles-art-atlas", ci, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}
