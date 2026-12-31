//! Embedded 3D Metallic Beveled Art-Text Atlas for the 《魔域》-style Combat Power
//! HUD Emblem & Center-Screen Surge Celebration (`art/cp_art_atlas.png`, 640×384).

use bevy_egui::egui::{self, Color32, ColorImage, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2};

use super::glyphs::{glyph_spec, measure_art_string, uv_px, ArtInk, CP_ART_PNG};

/// Lazily decode and cache `cp_art_atlas.png` on `ctx` (works in Native, WASM & software tests).
pub fn cp_atlas_texture(ctx: &egui::Context) -> Option<TextureHandle> {
    let id = egui::Id::new("xlqy.v3.cp_art_atlas.tex");
    if let Some(tex) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(tex);
    }
    let decoded = image::load_from_memory_with_format(CP_ART_PNG, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let (w, h) = decoded.dimensions();
    let ci = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], decoded.as_raw());
    let tex = ctx.load_texture("xlqy-v3-cp-art-atlas", ci, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

fn part([left, top, right, bottom]: [f32; 4]) -> Rect {
    Rect::from_min_max(Pos2::new(left, top), Pos2::new(right, bottom))
}

/// Paint sculpted 3D beveled art-digits/units anchored vertically at `center_y`.
/// When `centered == true`, `anchor_x` is the horizontal center; otherwise left edge.
#[allow(clippy::too_many_arguments)]
pub fn paint_art_string(
    painter: &Painter,
    tex: &TextureHandle,
    anchor_x: f32,
    center_y: f32,
    height_px: f32,
    text: &str,
    ink: ArtInk,
    centered: bool,
    alpha: f32,
) -> f32 {
    let total_w = measure_art_string(text, height_px, ink);
    let mut cursor = if centered { anchor_x - total_w * 0.5 } else { anchor_x };
    let tint = Color32::from_rgba_unmultiplied(255, 255, 255, (alpha.clamp(0.0, 1.0) * 255.0) as u8);
    for ch in text.chars() {
        if ch == ' ' {
            cursor += height_px * 0.24;
            continue;
        }
        if let Some((uv, aspect, adv)) = glyph_spec(ch, ink) {
            let draw_w = height_px * aspect;
            let cx = cursor + height_px * adv * 0.5;
            let r = Rect::from_center_size(Pos2::new(cx, center_y), Vec2::new(draw_w, height_px));
            painter.image(tex.id(), r, part(uv), tint);
            cursor += height_px * adv;
        }
    }
    total_w
}

/// Paint the brush-calligraphy gold seal character 「战」 centered at `center`.
pub fn paint_zhan_seal(painter: &Painter, tex: &TextureHandle, center: Pos2, size: f32, alpha: f32) {
    let uv = uv_px(3.0 * 64.0, 192.0, 64.0, 64.0);
    let tint = Color32::from_rgba_unmultiplied(255, 255, 255, (alpha.clamp(0.0, 1.0) * 255.0) as u8);
    painter.image(tex.id(), Rect::from_center_size(center, Vec2::splat(size)), part(uv), tint);
}

/// Paint the hero sculpted calligraphy banner 「战斗力」 (`surge == false`) or
/// 「战力飙升」 (`surge == true`) centered at `center`.
pub fn paint_hero_title(
    painter: &Painter,
    tex: &TextureHandle,
    center: Pos2,
    height_px: f32,
    surge_label: bool,
    alpha: f32,
) {
    let ox = if surge_label { 320.0 } else { 0.0 };
    let uv = uv_px(ox, 256.0, 320.0, 128.0);
    let w = height_px * (320.0 / 128.0);
    let tint = Color32::from_rgba_unmultiplied(255, 255, 255, (alpha.clamp(0.0, 1.0) * 255.0) as u8);
    painter.image(tex.id(), Rect::from_center_size(center, Vec2::new(w, height_px)), part(uv), tint);
}
