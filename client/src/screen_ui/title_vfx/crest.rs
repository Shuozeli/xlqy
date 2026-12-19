//! Core 60fps Title Crest painter (`paint_title_crest`) and Live Preview Stage
//! backdrop (`paint_showcase_backdrop`). Shared by BOTH live world overhead
//! titles AND the redesigned `称号图鉴` Live VFX Preview Stage.

use bevy_egui::egui::{
    Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2,
};

use super::motif::{classify_motif, lerp_color, palette_for, rgba, seed_f32, TitleMotif, TitlePalette};
use super::ornaments::{
    paint_back_mandala, paint_diamond, paint_ellipse_filled, paint_side_wings, paint_star_spark,
};
use super::particles::{paint_orbiting_comets, paint_rising_particles};

/// Render one complete 60fps Xianxia animated Title Crest centered at `center`.
///
/// Returns the core scroll plaque `Rect` (useful for layout & `UiRenderTree`
/// tracing).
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
        4.. => (t * 2.5 + phase_seed).sin() * 1.7 * scale,
        3 => (t * 2.1 + phase_seed).sin() * 1.2 * scale,
        2 => (t * 1.7 + phase_seed).sin() * 0.7 * scale,
        _ => 0.0,
    };
    let c = Pos2::new(center.x, center.y + bob);

    let char_count = trimmed.chars().count().max(2) as f32;
    let font_px = match tier {
        0 => 10.6,
        1 => 11.0,
        2 => 11.4,
        3 => 11.8,
        _ => 12.6,
    } * scale;
    let w = (char_count * (font_px * 1.18) + (if tier >= 3 { 32.0 } else { 24.0 }) * scale)
        .clamp(68.0 * scale, 168.0 * scale);
    let h = match tier {
        0 => 17.5,
        1 => 18.5,
        2 => 20.0,
        3 => 22.0,
        _ => 24.5,
    } * scale;

    // 1. Volumetric Multi-Layer Ambient Halo Glow
    let pulse = 0.85 + 0.15 * (t * 2.7 + phase_seed).sin();
    paint_ambient_halo(painter, c, w, h, tier, &pal, pulse);

    // 2. Rotating Celestial Mandala / Crossed Swords / Dragon Flame Crown / Starlight Orbits
    paint_back_mandala(painter, c, w, h, scale, tier, motif, &pal, t);

    // 3. Back Half of 3D Orbiting Comets (`sin < 0`)
    paint_orbiting_comets(painter, c, w, h, scale, tier, &pal, t, false);

    // 4. Ornate Side Wings / Auspicious Cloud Scrolls / Crystal Finials
    paint_side_wings(painter, c, w, h, scale, tier, motif, &pal, t);

    // 5. Royal Chamfered Obsidian-Metallic Scroll Plaque
    let plaque_rect = Rect::from_center_size(c, Vec2::new(w, h));
    paint_scroll_plaque(painter, plaque_rect, scale, tier, &pal);

    // 6. Animated Diagonal Metallic Light Sheen Sweep (`流光扫影`)
    if tier >= 2 {
        paint_sheen_sweep(painter, plaque_rect, scale, tier, &pal, t + phase_seed * 0.2);
    }

    // 7. Crisp Multi-Offset Outlined Luminous Calligraphy Text
    paint_calligraphy_text(painter, c, w, font_px, scale, trimmed, tier, &pal, t);

    // 8. Front Half of 3D Orbiting Comets (`sin >= 0`)
    paint_orbiting_comets(painter, c, w, h, scale, tier, &pal, t, true);

    // 9. Continuous Rising Motif Particles (sparks / embers / petals / stardust)
    paint_rising_particles(painter, c, w, h, scale, tier, motif, &pal, t, seed);

    plaque_rect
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
        paint_ellipse_filled(painter, center, w * 0.58, h * 0.72, rgba(pal.aura_rgb, 0.10), 20);
        return;
    }
    let outer_alpha = match tier {
        1 => 0.14,
        2 => 0.18,
        3 => 0.24,
        _ => 0.30,
    } * pulse;
    paint_ellipse_filled(painter, center, w * 0.84, h * 1.24, rgba(pal.aura_rgb, outer_alpha * 0.48), 26);
    paint_ellipse_filled(painter, center, w * 0.68, h * 0.94, rgba(pal.aura_rgb, outer_alpha), 24);
    if tier >= 3 {
        paint_ellipse_filled(
            painter,
            center,
            w * 0.54,
            h * 0.66,
            rgba(pal.accent_rgb, outer_alpha * 0.85),
            20,
        );
    }
}

fn paint_scroll_plaque(painter: &Painter, rect: Rect, scale: f32, tier: u8, pal: &TitlePalette) {
    let bevel = (rect.height() * (if tier >= 3 { 0.42 } else { 0.32 })).min(11.0 * scale);
    let cy = rect.center().y;
    let pts = vec![
        Pos2::new(rect.left() + bevel, rect.top()),
        Pos2::new(rect.right() - bevel, rect.top()),
        Pos2::new(rect.right(), cy),
        Pos2::new(rect.right() - bevel, rect.bottom()),
        Pos2::new(rect.left() + bevel, rect.bottom()),
        Pos2::new(rect.left(), cy),
    ];
    // Deep lacquer core + bright outer rim
    painter.add(Shape::convex_polygon(
        pts,
        pal.plaque_bg,
        Stroke::new((if tier >= 4 { 1.75 } else { 1.35 }) * scale, pal.border_outer),
    ));

    // Upper luminous energy band inside the scroll
    let band_inset = 2.0 * scale;
    let band_bevel = (bevel - band_inset * 0.6).max(2.0 * scale);
    let band_pts = vec![
        Pos2::new(rect.left() + band_bevel, rect.top() + band_inset),
        Pos2::new(rect.right() - band_bevel, rect.top() + band_inset),
        Pos2::new(rect.right() - band_inset * 1.1, cy),
        Pos2::new(rect.left() + band_inset * 1.1, cy),
    ];
    painter.add(Shape::convex_polygon(band_pts, pal.plaque_band, Stroke::NONE));

    // Inner specular gold/silver filigree frame for Tier >= 2
    if tier >= 2 {
        let ins = 2.4 * scale;
        let ib = (bevel - ins * 0.7).max(2.0 * scale);
        let inner = vec![
            Pos2::new(rect.left() + ib, rect.top() + ins),
            Pos2::new(rect.right() - ib, rect.top() + ins),
            Pos2::new(rect.right() - ins, cy),
            Pos2::new(rect.right() - ib, rect.bottom() - ins),
            Pos2::new(rect.left() + ib, rect.bottom() - ins),
            Pos2::new(rect.left() + ins, cy),
            Pos2::new(rect.left() + ib, rect.top() + ins),
        ];
        painter.add(Shape::line(
            inner,
            Stroke::new(0.8 * scale, rgba(pal.sheen_rgb, if tier >= 4 { 0.68 } else { 0.45 })),
        ));
    }
}

fn paint_sheen_sweep(
    painter: &Painter,
    rect: Rect,
    scale: f32,
    tier: u8,
    pal: &TitlePalette,
    t: f32,
) {
    let period = if tier >= 4 { 1.85 } else if tier == 3 { 2.35 } else { 2.9 };
    let u = (t / period).fract();
    // Active sweep spans 0.0..0.45 of the cycle; brief pause in between feels regal.
    if u > 0.48 {
        return;
    }
    let prog = u / 0.48;
    let band_w = (if tier >= 4 { 18.0 } else { 13.0 }) * scale;
    let skew = rect.height() * 0.42;
    let cx = rect.left() - band_w + prog * (rect.width() + band_w * 2.0);
    let top_l = (cx - band_w * 0.5 + skew).clamp(rect.left() + 4.0 * scale, rect.right() - 4.0 * scale);
    let top_r = (cx + band_w * 0.5 + skew).clamp(rect.left() + 4.0 * scale, rect.right() - 4.0 * scale);
    let bot_l = (cx - band_w * 0.5 - skew).clamp(rect.left() + 4.0 * scale, rect.right() - 4.0 * scale);
    let bot_r = (cx + band_w * 0.5 - skew).clamp(rect.left() + 4.0 * scale, rect.right() - 4.0 * scale);
    if top_r <= top_l + 1.0 || bot_r <= bot_l + 1.0 {
        return;
    }
    let alpha = (prog * 3.5).min(1.0) * ((1.0 - prog) * 3.5).min(1.0) * (if tier >= 4 { 0.34 } else { 0.24 });
    let ribbon = vec![
        Pos2::new(top_l, rect.top() + 1.5 * scale),
        Pos2::new(top_r, rect.top() + 1.5 * scale),
        Pos2::new(bot_r, rect.bottom() - 1.5 * scale),
        Pos2::new(bot_l, rect.bottom() - 1.5 * scale),
    ];
    painter.add(Shape::convex_polygon(ribbon, rgba(pal.sheen_rgb, alpha), Stroke::NONE));
}

#[allow(clippy::too_many_arguments)]
fn paint_calligraphy_text(
    painter: &Painter,
    center: Pos2,
    w: f32,
    font_px: f32,
    scale: f32,
    title: &str,
    tier: u8,
    pal: &TitlePalette,
    t: f32,
) {
    let font = crate::screen_ui::fonts::modern(font_px);
    let text_pos = Pos2::new(center.x, center.y - 0.3 * scale);
    // Crisp dark 4-direction outline + deeper drop shadow for 100% map legibility
    let o = (1.05 * scale).max(0.9);
    for (dx, dy) in [(-o, 0.0), (o, 0.0), (0.0, -o), (0.0, o), (0.0, o * 1.45)] {
        painter.text(
            Pos2::new(text_pos.x + dx, text_pos.y + dy),
            Align2::CENTER_CENTER,
            title,
            font.clone(),
            pal.text_shadow,
        );
    }
    // Soft luminous glow echo behind characters for Tier >= 3
    if tier >= 3 {
        let bloom_a = 0.28 + 0.14 * (t * 3.4).sin().abs();
        painter.text(
            Pos2::new(text_pos.x, text_pos.y - 0.6 * scale),
            Align2::CENTER_CENTER,
            title,
            font.clone(),
            rgba(pal.aura_rgb, bloom_a),
        );
    }
    // Breathing gilded foreground ink
    let shimmer = if tier >= 3 { (t * 3.0).sin() * 0.5 + 0.5 } else { 0.0 };
    let ink = lerp_color(pal.text_fg, pal.text_hot, shimmer * (if tier >= 4 { 0.65 } else { 0.38 }));
    painter.text(text_pos, Align2::CENTER_CENTER, title, font, ink);

    // Flanking miniature geometric diamond pips inside the plaque ends
    if tier >= 1 {
        let pip_dx = w * 0.5 - (if tier >= 3 { 11.5 } else { 8.5 }) * scale;
        let pip_r = (if tier >= 4 { 2.2 } else { 1.7 }) * scale;
        for &side in &[-1.0_f32, 1.0] {
            paint_diamond(
                painter,
                Pos2::new(center.x + side * pip_dx, center.y),
                pip_r,
                pip_r,
                pal.border_inner,
                pal.border_outer,
            );
        }
    }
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

    // Smooth 5-step feathered radial nebula glow (mimics GPU radial shader)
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
    // Subtle twinkling starfield across the showcase canvas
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
