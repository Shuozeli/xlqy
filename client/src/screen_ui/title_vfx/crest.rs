//! Core 60fps Carved-Calligraphy Title Crest painter (`paint_title_crest`) and
//! Live Preview Stage backdrop (`paint_showcase_backdrop`).
//!
//! Renders sculpted 3D calligraphic art-text from `art_atlas` over a feathered
//! dark-ink contrast cushion (NO boxy solid frame!), layered with rotating
//! mandalas/flames/wings, 3D orbiting comets, rising motif particles, and a
//! subtle gliding metallic sheen. Used in `称号图鉴` Live Preview Stage and as
//! the deterministic software-renderer fallback when GPU `Material2d` is absent.

use bevy_egui::egui::{
    Align2, Color32, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2,
};

use super::art_atlas::{egui_art_atlas, title_egui_uv};
use super::motif::{classify_motif, lerp_color, palette_for, rgba, seed_f32, TitleMotif, TitlePalette};
use super::ornaments::{
    paint_back_mandala, paint_ellipse_filled, paint_side_wings, paint_star_spark,
};
use super::particles::{paint_orbiting_comets, paint_rising_particles};

/// Render one complete 60fps Xianxia animated Calligraphy Title Crest centered at `center`.
///
/// Returns the visual bounding `Rect` (for layout & `UiRenderTree` tracing).
#[allow(clippy::too_many_arguments)]
pub fn paint_title_crest(
    painter: &Painter,
    center: Pos2,
    scale: f32,
    title: &str,
    tier: u8,
    motif_override: Option<TitleMotif>,
    now: f64,
    seed: u32,
) -> Rect {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Rect::from_center_size(center, Vec2::ZERO);
    }
    let t = now as f32;
    let motif = motif_override.unwrap_or_else(|| classify_motif(trimmed, tier));
    let pal = palette_for(motif, tier);
    let phase_seed = seed_f32(seed) * 6.283;

    // Gentle ethereal levitation bobbing for higher tiers.
    let bob = match tier {
        4.. => (t * 2.4 + phase_seed).sin() * 1.6 * scale,
        3 => (t * 2.0 + phase_seed).sin() * 1.1 * scale,
        2 => (t * 1.7 + phase_seed).sin() * 0.65 * scale,
        _ => 0.0,
    };
    let c = Pos2::new(center.x, center.y + bob);

    // Strip dimensions tuned for crisp 512x96 calligraphic art-text readability
    let w = match tier {
        0 => 116.0,
        1 => 124.0,
        2 => 132.0,
        3 => 142.0,
        _ => 154.0,
    } * scale;
    let h = w * (96.0 / 512.0);
    let bounds = Rect::from_center_size(c, Vec2::new(w * 0.78, h * 1.12));

    // 1. Volumetric Multi-Layer Ambient Halo Glow (no hard box!)
    let pulse = 0.86 + 0.14 * (t * 2.5 + phase_seed).sin();
    paint_ambient_halo(painter, c, w * 0.72, h * 1.05, tier, &pal, pulse);

    // 2. Rotating Celestial Mandala / Crossed Swords / Dragon Flame Crown / Starlight Orbits
    paint_back_mandala(painter, c, w * 0.68, h * 0.92, scale, tier, motif, &pal, t);

    // 3. Back Half of 3D Orbiting Comets (`sin < 0`)
    paint_orbiting_comets(painter, c, w * 0.72, h * 0.98, scale, tier, &pal, t, false);

    // 4. Ornate Side Wing Wisps / Cloud Finials (Tier >= 2, subtle framing)
    if tier >= 2 {
        paint_side_wings(painter, c, w * 0.72, h * 0.90, scale * 0.85, tier, motif, &pal, t);
    }

    // 5. Soft Feathered Dark-Ink Contrast Cushion (ensures 100% legibility on ANY bright aura/map)
    paint_contrast_cushion(painter, c, w * 0.42, h * 0.56, tier);

    // 6. Sculpted 3D Metallic Calligraphy Art-Text Sprite (or text: a title without art, or not in Chinese)
    if let (Some(tex), Some(uv)) = (egui_art_atlas(painter.ctx()), title_egui_uv(trimmed)) {
        let img_rect = Rect::from_center_size(c, Vec2::new(w, h));
        // Subtle luminous echo behind Tier >= 3 calligraphy
        if tier >= 3 {
            let bloom_a = ((0.18 + 0.10 * (t * 3.1).sin().abs()) * 255.0) as u8;
            let tint = Color32::from_rgba_unmultiplied(
                pal.aura_rgb[0],
                pal.aura_rgb[1],
                pal.aura_rgb[2],
                bloom_a,
            );
            let glow_rect = img_rect.expand(1.8 * scale);
            painter.image(tex.id(), glow_rect, uv, tint);
        }
        // Crisp razor-sharp primary calligraphy art-text
        painter.image(tex.id(), img_rect, uv, Color32::WHITE);

        // Restrained gliding specular glint across characters for Tier >= 2
        if tier >= 2 {
            paint_restrained_glint(painter, img_rect, scale, tier, &pal, t + phase_seed * 0.2);
        }
    } else {
        paint_fallback_text(painter, c, scale, &xlqy_core::i18n::display_name(trimmed), tier, &pal, t);
    }

    // 7. Front Half of 3D Orbiting Comets (`sin >= 0`)
    paint_orbiting_comets(painter, c, w * 0.72, h * 0.98, scale, tier, &pal, t, true);

    // 8. Continuous Rising Motif Particles (sparks / embers / petals / stardust)
    paint_rising_particles(painter, c, w * 0.72, h * 0.98, scale, tier, motif, &pal, t, seed);

    bounds
}

fn paint_ambient_halo(
    painter: &Painter,
    center: Pos2,
    w: f32,
    h: f32,
    tier: u8,
    pal: &TitlePalette,
    pulse: f32,
) {
    if tier == 0 {
        paint_ellipse_filled(painter, center, w * 0.56, h * 0.70, rgba(pal.aura_rgb, 0.08), 20);
        return;
    }
    let outer_alpha = match tier {
        1 => 0.13,
        2 => 0.17,
        3 => 0.22,
        _ => 0.28,
    } * pulse;
    paint_ellipse_filled(painter, center, w * 0.86, h * 1.24, rgba(pal.aura_rgb, outer_alpha * 0.44), 26);
    paint_ellipse_filled(painter, center, w * 0.66, h * 0.90, rgba(pal.aura_rgb, outer_alpha), 24);
    if tier >= 3 {
        paint_ellipse_filled(
            painter,
            center,
            w * 0.48,
            h * 0.62,
            rgba(pal.accent_rgb, outer_alpha * 0.75),
            20,
        );
    }
}

fn paint_contrast_cushion(painter: &Painter, center: Pos2, rx: f32, ry: f32, tier: u8) {
    let base_a = if tier >= 3 { 0.34 } else { 0.26 };
    paint_ellipse_filled(painter, center, rx * 1.28, ry * 1.18, rgba([5, 7, 11], base_a * 0.55), 24);
    paint_ellipse_filled(painter, center, rx * 0.92, ry * 0.86, rgba([4, 6, 10], base_a), 22);
}

fn paint_restrained_glint(
    painter: &Painter,
    rect: Rect,
    scale: f32,
    tier: u8,
    pal: &TitlePalette,
    t: f32,
) {
    let period = if tier >= 4 { 2.2 } else if tier == 3 { 2.7 } else { 3.2 };
    let u = (t / period).fract();
    if u > 0.44 {
        return;
    }
    let prog = u / 0.44;
    let gx = rect.left() + rect.width() * (0.14 + prog * 0.72);
    let gy = rect.center().y - (prog - 0.5).abs() * 2.0 * scale;
    let fade = (prog * 3.5).min(1.0) * ((1.0 - prog) * 3.5).min(1.0);
    paint_star_spark(
        painter,
        Pos2::new(gx, gy),
        (if tier >= 4 { 4.2 } else { 3.1 }) * scale * fade,
        rgba(pal.sheen_rgb, 0.62 * fade),
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_fallback_text(
    painter: &Painter,
    center: Pos2,
    scale: f32,
    title: &str,
    tier: u8,
    pal: &TitlePalette,
    t: f32,
) {
    let font_px = match tier {
        0 => 12.0,
        1 => 12.5,
        2 => 13.0,
        3 => 13.8,
        _ => 14.5,
    } * scale;
    let font = crate::screen_ui::fonts::modern(font_px);
    let o = (1.3 * scale).max(1.0);
    for (dx, dy) in [
        (-o, 0.0), (o, 0.0), (0.0, -o), (0.0, o),
        (-o * 0.75, -o * 0.75), (o * 0.75, -o * 0.75),
        (-o * 0.75, o * 0.75), (o * 0.75, o * 0.75),
        (0.0, o * 1.6),
    ] {
        painter.text(
            Pos2::new(center.x + dx, center.y + dy),
            Align2::CENTER_CENTER,
            title,
            font.clone(),
            pal.text_shadow,
        );
    }
    let shimmer = if tier >= 3 { (t * 2.8).sin() * 0.5 + 0.5 } else { 0.0 };
    let ink = lerp_color(pal.text_fg, pal.text_hot, shimmer * 0.45);
    painter.text(center, Align2::CENTER_CENTER, title, font, ink);
}

/// Paint the starlit obsidian-jade Live VFX Showcase backdrop used in `称号图鉴`
/// with smooth 5-layer feathered radial glow (zero hard oval seam).
pub fn paint_showcase_backdrop(
    painter: &Painter,
    rect: Rect,
    scale: f32,
    tier: u8,
    motif: TitleMotif,
    now: f64,
) {
    let pal = palette_for(motif, tier);
    let t = now as f32;
    let rad = CornerRadius::same((10.0 * scale) as u8);
    painter.rect_filled(rect, rad, Color32::from_rgba_unmultiplied(9, 13, 20, 242));

    let stage_c = Pos2::new(rect.center().x, rect.center().y - 6.0 * scale);
    let pulse = 0.88 + 0.12 * (t * 2.2).sin();
    let max_rx = rect.width() * 0.48;
    let max_ry = rect.height() * 0.46;
    for &(frac, a) in &[(1.00_f32, 0.032_f32), (0.80, 0.040), (0.60, 0.052), (0.42, 0.068), (0.25, 0.082)] {
        paint_ellipse_filled(
            painter,
            stage_c,
            max_rx * frac,
            max_ry * frac,
            rgba(pal.aura_rgb, a * pulse),
            28,
        );
    }
    for i in 0..20u32 {
        let sx = rect.left() + (0.05 + seed_f32(i * 19 + 3) * 0.90) * rect.width();
        let sy = rect.top() + (0.10 + seed_f32(i * 31 + 7) * 0.78) * rect.height();
        let tw = ((t * (1.8 + seed_f32(i * 13) * 2.0) + i as f32).sin() * 0.5 + 0.5).powi(2);
        paint_star_spark(
            painter,
            Pos2::new(sx, sy),
            (1.1 + tw * 1.55) * scale,
            rgba(pal.sheen_rgb, 0.14 + tw * 0.44),
        );
    }
    painter.rect_stroke(
        rect,
        rad,
        Stroke::new(1.1 * scale, rgba(pal.aura_rgb, 0.50)),
        StrokeKind::Inside,
    );
}
