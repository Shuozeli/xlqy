//! Embedded Calligraphy Art-Text & SDF Atlas registry for XLQY 3.0 Titles.
//!
//! Backed by SIL OFL 1.1 NotoSerifSC Heavy carved calligraphy atlases baked by
//! `tools/bake_v3_art_atlases.py`:
//! - `art/titles_art_atlas.png` (1024x1152 RGBA): pre-shaded 3D metallic
//!   calligraphy strips for `称号图鉴` Live Stage & software snapshot tests.
//! - `art/titles_sdf_atlas.png` (1024x1152 L8): exact Euclidean SDF cells fed
//!   into the Bevy 0.19 WebGL2/Native WGSL shader (`game_render::title_shader`).

use bevy_egui::egui::{self, ColorImage, Pos2, Rect, TextureHandle, TextureOptions};

use super::motif::TitleMotif;

pub const ATLAS_COLS: u32 = 2;
pub const ATLAS_ROWS: u32 = 12;

pub const TITLES_ART_PNG: &[u8] = include_bytes!("art/titles_art_atlas.png");
pub const TITLES_SDF_PNG: &[u8] = include_bytes!("art/titles_sdf_atlas.png");

/// Return `(u0, v0, u_span, v_span)` into the 2×12 title atlas if `title` is baked.
pub fn title_atlas_cell_uv(title: &str) -> Option<[f32; 4]> {
    let trimmed = title.trim();
    let canonical = [
        xlqy_core::tr!("初入仙途"),
        xlqy_core::tr!("三飞问道"),
        xlqy_core::tr!("四飞登仙"),
        xlqy_core::tr!("神仙眷侣"),
        xlqy_core::tr!("华中试炼者"),
        xlqy_core::tr!("天命打宝人"),
        xlqy_core::tr!("绝世神匠"),
        xlqy_core::tr!("魔尊克星"),
        xlqy_core::tr!("五神镇压者"),
        xlqy_core::tr!("登云客"),
        xlqy_core::tr!("破界者"),
        xlqy_core::tr!("登峰造极"),
        xlqy_core::tr!("摘星问道"),
        xlqy_core::tr!("凌霄尊者"),
        xlqy_core::tr!("通天剑圣"),
        xlqy_core::tr!("灵兽知己"),
        xlqy_core::tr!("神兽之主"),
        xlqy_core::tr!("万兽至尊"),
        xlqy_core::tr!("御风仙尊"),
        xlqy_core::tr!("点石成金"),
        xlqy_core::tr!("金身护体"),
        xlqy_core::tr!("江南巨贾"),
        xlqy_core::tr!("富甲九州"),
    ];
    let idx = canonical.iter().position(|&n| n == trimmed)? as u32;
    let col = idx % ATLAS_COLS;
    let row = idx / ATLAS_COLS;
    let du = 1.0 / ATLAS_COLS as f32;
    let dv = 1.0 / ATLAS_ROWS as f32;
    Some([col as f32 * du, row as f32 * dv, du, dv])
}

/// Convenience `egui::Rect` UV coordinates for a baked title strip.
pub fn title_egui_uv(title: &str) -> Option<Rect> {
    let [u0, v0, du, dv] = title_atlas_cell_uv(title)?;
    Some(Rect::from_min_max(Pos2::new(u0, v0), Pos2::new(u0 + du, v0 + dv)))
}

/// Map a title & motif to one of the 5 WGSL mathematical VFX shader modes:
/// `0` = 龙炎神火 (Domain-Warped FBM Fire)
/// `1` = 九霄神雷 (Voronoi Thunder + Twin Harmonic Bolts)
/// `2` = 御剑仙轮 (Polar God-Rays + Rotating Mandala)
/// `3` = 鸿蒙幻彩 (Inigo Quilez Cosine Rainbow Prism)
/// `4` = 冰魄寒霜 (Voronoi Frost Facets + Jade Mist)
pub fn shader_mode_for_title(title: &str, motif: TitleMotif, tier: u8) -> u32 {
    if title.contains(xlqy_core::tr!("魔尊")) || title.contains(xlqy_core::tr!("破界")) {
        return 1;
    }
    if title.contains(xlqy_core::tr!("五神")) {
        return 0;
    }
    if title.contains(xlqy_core::tr!("绝世")) || title.contains(xlqy_core::tr!("万兽")) {
        return 3;
    }
    match motif {
        TitleMotif::DragonFlame => 0,
        TitleMotif::AzureCrystal => 1,
        TitleMotif::SwordSovereign | TitleMotif::ImperialWealth => 2,
        TitleMotif::CelestialBeast => 3,
        TitleMotif::ImmortalCloud | TitleMotif::JadeLotus | TitleMotif::CloudJade => {
            if tier >= 4 { 2 } else { 4 }
        }
    }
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
