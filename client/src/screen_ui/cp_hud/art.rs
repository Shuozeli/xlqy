//! Embedded 3D Metallic Beveled Art-Text Atlas for the 《魔域》-style Combat Power
//! HUD Emblem & Center-Screen Surge Celebration (`art/cp_art_atlas.png`, 640×384).
//!
//! Layout baked by `tools/bake_v3_art_atlases.py`:
//! - Rows 0..2 (`y = 0, 64, 128`, 16 cells of `40×64`):
//!   `0 1 2 3 4 5 6 7 8 9 , + - ▲ ▼ .` in Molten Gold (0), Emerald (1), Crimson (2).
//! - Row 3 (`y = 192`, 10 cells of `64×64`):
//!   `万 亿 千 战` (Gold 0..3), `万 亿 千` (Emerald 4..6), `万 亿 千` (Crimson 7..9).
//! - Rows 4..5 (`y = 256..384`, 2 cells of `320×128`):
//!   `战斗力` (`x = 0..320`), `战力飙升` (`x = 320..640`).

use bevy_egui::egui::{self, Color32, ColorImage, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2};

const CP_ART_PNG: &[u8] = include_bytes!("art/cp_art_atlas.png");
const ATLAS_W: f32 = 640.0;
const ATLAS_H: f32 = 384.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArtInk {
    Gold,
    Emerald,
    Crimson,
}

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

fn uv_px(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_max(
        Pos2::new(x / ATLAS_W, y / ATLAS_H),
        Pos2::new((x + w) / ATLAS_W, (y + h) / ATLAS_H),
    )
}

/// Lookup `(uv, width_to_height_aspect, advance_ratio)` for one art glyph.
fn glyph_spec(ch: char, ink: ArtInk) -> Option<(Rect, f32, f32)> {
    let row = match ink {
        ArtInk::Gold => 0.0,
        ArtInk::Emerald => 1.0,
        ArtInk::Crimson => 2.0,
    };
    let narrow = match ch {
        '0' => Some((0, 0.56)),
        '1' => Some((1, 0.48)),
        '2' => Some((2, 0.56)),
        '3' => Some((3, 0.56)),
        '4' => Some((4, 0.56)),
        '5' => Some((5, 0.56)),
        '6' => Some((6, 0.56)),
        '7' => Some((7, 0.54)),
        '8' => Some((8, 0.56)),
        '9' => Some((9, 0.56)),
        ',' => Some((10, 0.30)),
        '+' => Some((11, 0.52)),
        '-' => Some((12, 0.44)),
        '▲' => Some((13, 0.62)),
        '▼' => Some((14, 0.62)),
        '.' => Some((15, 0.28)),
        _ => None,
    };
    if let Some((col, adv)) = narrow {
        return Some((uv_px(col as f32 * 40.0, row * 64.0, 40.0, 64.0), 40.0 / 64.0, adv));
    }
    let cjk_col = match (ch, ink) {
        ('万', ArtInk::Gold) => Some(0),
        ('亿', ArtInk::Gold) => Some(1),
        ('千', ArtInk::Gold) => Some(2),
        ('战', _) => Some(3),
        ('万', ArtInk::Emerald) => Some(4),
        ('亿', ArtInk::Emerald) => Some(5),
        ('千', ArtInk::Emerald) => Some(6),
        ('万', ArtInk::Crimson) => Some(7),
        ('亿', ArtInk::Crimson) => Some(8),
        ('千', ArtInk::Crimson) => Some(9),
        _ => None,
    }?;
    Some((uv_px(cjk_col as f32 * 64.0, 192.0, 64.0, 64.0), 1.0, 0.88))
}

/// Measure total pixel width of an art-text numeric/unit string at `height_px`.
pub fn measure_art_string(text: &str, height_px: f32, ink: ArtInk) -> f32 {
    let mut total = 0.0;
    for ch in text.chars() {
        if ch == ' ' {
            total += height_px * 0.24;
        } else if let Some((_, _, adv)) = glyph_spec(ch, ink) {
            total += height_px * adv;
        }
    }
    total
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
            painter.image(tex.id(), r, uv, tint);
            cursor += height_px * adv;
        }
    }
    total_w
}

/// Paint the brush-calligraphy gold seal character 「战」 centered at `center`.
pub fn paint_zhan_seal(painter: &Painter, tex: &TextureHandle, center: Pos2, size: f32, alpha: f32) {
    let uv = uv_px(3.0 * 64.0, 192.0, 64.0, 64.0);
    let tint = Color32::from_rgba_unmultiplied(255, 255, 255, (alpha.clamp(0.0, 1.0) * 255.0) as u8);
    painter.image(tex.id(), Rect::from_center_size(center, Vec2::splat(size)), uv, tint);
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
    painter.image(tex.id(), Rect::from_center_size(center, Vec2::new(w, height_px)), uv, tint);
}

/// Format an unsigned integer with comma thousand separators (e.g. `35,591`).
pub fn format_commas(mut n: u64) -> String {
    if n == 0 {
        return "0".to_string();
    }
    let mut groups = Vec::new();
    while n > 0 {
        if n >= 1000 {
            groups.push(format!("{:03}", n % 1000));
        } else {
            groups.push(format!("{n}"));
        }
        n /= 1000;
    }
    groups.reverse();
    groups.join(",")
}
