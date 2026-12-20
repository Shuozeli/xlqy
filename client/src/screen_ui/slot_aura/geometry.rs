//! Geometric primitives for Web-Legend (网页传奇) equipment slot VFX:
//! - Arc-length-parameterized rounded-rect perimeter sampling
//! - Clipped 45° multi-layer specular gloss sweep (双道金属斜扫刀光)
//! - Clipped rotating conic holy rays (内圈转动圣光)
//! - Crisp 8-ray needle lens flare stars (锐利八芒星芒)
//! - Forged gilded corner brackets (鎏金包角)

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy_egui::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke};

pub(crate) fn rgba(rgb: [u8; 3], alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        rgb[0],
        rgb[1],
        rgb[2],
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

/// True arc-length-parameterized point along a rounded rectangle's clockwise
/// perimeter (`u in [0.0, 1.0)`), guaranteeing silky-smooth constant linear
/// speed across both straight edges and rounded corners.
pub(crate) fn perimeter_point(rect: Rect, radius: f32, u: f32) -> Pos2 {
    let r = radius.clamp(0.0, (rect.width().min(rect.height()) * 0.5).max(0.0));
    let top_len = (rect.width() - 2.0 * r).max(0.0);
    let side_len = (rect.height() - 2.0 * r).max(0.0);
    let arc_len = FRAC_PI_2 * r;
    let total = 2.0 * (top_len + side_len) + 4.0 * arc_len;
    if total <= 1e-4 {
        return rect.center();
    }
    let mut d = u.rem_euclid(1.0) * total;

    if d <= top_len {
        return Pos2::new(rect.left() + r + d, rect.top());
    }
    d -= top_len;
    if d <= arc_len && r > 0.0 {
        let a = -FRAC_PI_2 + (d / arc_len) * FRAC_PI_2;
        return Pos2::new(rect.right() - r + a.cos() * r, rect.top() + r + a.sin() * r);
    }
    d -= arc_len;
    if d <= side_len {
        return Pos2::new(rect.right(), rect.top() + r + d);
    }
    d -= side_len;
    if d <= arc_len && r > 0.0 {
        let a = (d / arc_len) * FRAC_PI_2;
        return Pos2::new(rect.right() - r + a.cos() * r, rect.bottom() - r + a.sin() * r);
    }
    d -= arc_len;
    if d <= top_len {
        return Pos2::new(rect.right() - r - d, rect.bottom());
    }
    d -= top_len;
    if d <= arc_len && r > 0.0 {
        let a = FRAC_PI_2 + (d / arc_len) * FRAC_PI_2;
        return Pos2::new(rect.left() + r + a.cos() * r, rect.bottom() - r + a.sin() * r);
    }
    d -= arc_len;
    if d <= side_len {
        return Pos2::new(rect.left(), rect.bottom() - r - d);
    }
    d -= side_len;
    if r > 0.0 {
        let a = PI + (d / arc_len.max(1e-4)).clamp(0.0, 1.0) * FRAC_PI_2;
        Pos2::new(rect.left() + r + a.cos() * r, rect.top() + r + a.sin() * r)
    } else {
        rect.left_top()
    }
}

/// Slowly rotating conic radiant sun-rays strictly clipped inside the slot interior.
pub(crate) fn paint_conic_rays(
    painter: &Painter,
    inner: Rect,
    t: f32,
    ray_count: usize,
    rgb: [u8; 3],
    alpha: f32,
) {
    if ray_count == 0 || alpha <= 0.005 {
        return;
    }
    let c = inner.center();
    let rad = inner.width().hypot(inner.height()) * 0.65;
    let half_w = TAU / (ray_count as f32 * 4.4);
    let base_rot = t * 0.62;
    for i in 0..ray_count {
        let a = base_rot + (i as f32 / ray_count as f32) * TAU;
        let pulse = 0.72 + 0.28 * (t * 2.4 + i as f32 * 1.3).sin();
        let col = rgba(rgb, alpha * pulse);
        let p1 = Pos2::new(c.x + (a - half_w).cos() * rad, c.y + (a - half_w).sin() * rad);
        let p2 = Pos2::new(c.x + (a + half_w).cos() * rad, c.y + (a + half_w).sin() * rad);
        painter.add(Shape::convex_polygon(vec![c, p1, p2], col, Stroke::NONE));
    }
}

/// Classic Web-Legend 45° dual-ribbon specular gloss sweep (`网页传奇双道斜扫闪光`),
/// rendered strictly inside a clipped painter so zero pixels ever bleed outside the slot.
///
/// Returns `(sweep_active, sweep_progress_0_to_1)` so corner star glints can sync to it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_legend_diagonal_sweep(
    clipped: &Painter,
    rect: Rect,
    scale: f32,
    outer_rgb: [u8; 3],
    core_rgb: [u8; 3],
    t: f32,
    cycle_secs: f32,
    active_frac: f32,
    dual_band: bool,
    intensity: f32,
) -> Option<f32> {
    let u = (t / cycle_secs).rem_euclid(1.0);
    if u > active_frac {
        return None;
    }
    // Smooth snappy ease-in-out glide like forged metallic sheen under light
    let raw = u / active_frac;
    let prog = raw * raw * (3.0 - 2.0 * raw);
    let env = (raw * 4.2).min(1.0) * ((1.0 - raw) * 4.2).min(1.0);
    let skew = rect.height() * 0.56;
    let margin = rect.width() * 0.55 + skew;
    let cx = rect.left() - margin + prog * (rect.width() + margin * 2.0);
    let main_w = (rect.width() * 0.24).max(7.5 * scale);

    // Primary luminous specular ribbon: outer warm bloom -> molten gold -> razor white core
    paint_tilted_strip(clipped, rect, cx, skew, main_w * 2.05, rgba(outer_rgb, env * 0.24 * intensity));
    paint_tilted_strip(clipped, rect, cx, skew, main_w * 1.10, rgba(core_rgb, env * 0.50 * intensity));
    paint_tilted_strip(clipped, rect, cx, skew, main_w * 0.36, rgba([255, 255, 248], env * 0.84 * intensity));

    // Iconic Web-Legend trailing slim secondary flash bar (`双道刀光`)
    if dual_band {
        let cx2 = cx - main_w * 1.48;
        paint_tilted_strip(clipped, rect, cx2, skew, main_w * 0.62, rgba(outer_rgb, env * 0.22 * intensity));
        paint_tilted_strip(clipped, rect, cx2, skew, main_w * 0.24, rgba([255, 253, 232], env * 0.72 * intensity));
    }
    Some(prog)
}

fn paint_tilted_strip(
    clipped: &Painter,
    rect: Rect,
    cx: f32,
    skew: f32,
    width: f32,
    color: Color32,
) {
    if width <= 0.3 || color.a() == 0 {
        return;
    }
    let hw = width * 0.5;
    let pts = vec![
        Pos2::new(cx - hw + skew, rect.top() - 1.0),
        Pos2::new(cx + hw + skew, rect.top() - 1.0),
        Pos2::new(cx + hw - skew, rect.bottom() + 1.0),
        Pos2::new(cx - hw - skew, rect.bottom() + 1.0),
    ];
    clipped.add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

/// Forged gilded L-corner accents (`鎏金包角`) anchoring the 4 corners of high-tier frames.
pub(crate) fn paint_gilded_corners(
    painter: &Painter,
    rect: Rect,
    scale: f32,
    outer_rgb: [u8; 3],
    highlight_rgb: [u8; 3],
    alpha: f32,
    len_px: f32,
) {
    let len = len_px * scale;
    let st_out = Stroke::new(2.1 * scale, rgba(outer_rgb, alpha * 0.92));
    let st_hi = Stroke::new(1.05 * scale, rgba(highlight_rgb, alpha));
    let inset = 0.5 * scale;
    let r = rect.shrink(inset);
    for (p, dx, dy) in [
        (r.left_top(), len, len),
        (r.right_top(), -len, len),
        (r.left_bottom(), len, -len),
        (r.right_bottom(), -len, -len),
    ] {
        painter.line_segment([p, Pos2::new(p.x + dx, p.y)], st_out);
        painter.line_segment([p, Pos2::new(p.x, p.y + dy)], st_out);
        painter.line_segment([p, Pos2::new(p.x + dx * 0.72, p.y)], st_hi);
        painter.line_segment([p, Pos2::new(p.x, p.y + dy * 0.72)], st_hi);
    }
}

/// Sharp 8-ray Web-Legend needle lens flare (`锐利十字八芒星芒`) — slender tapering
/// specular spikes with a blazing white pinhole core (never a chunky stubby diamond).
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_needle_flare(
    painter: &Painter,
    pos: Pos2,
    radius: f32,
    scale: f32,
    halo_rgb: [u8; 3],
    spike_rgb: [u8; 3],
    alpha: f32,
    diag_ratio: f32,
) {
    if radius <= 0.6 || alpha <= 0.02 {
        return;
    }
    // Soft bloom aura behind the pinpoint flare
    painter.circle_filled(pos, radius * 0.52, rgba(halo_rgb, alpha * 0.34));
    painter.circle_filled(pos, radius * 0.28, rgba(spike_rgb, alpha * 0.58));

    // Primary razor-slender + cross spikes
    let w = (radius * 0.115).max(0.55 * scale);
    let h_spike = vec![
        Pos2::new(pos.x - radius, pos.y),
        Pos2::new(pos.x, pos.y - w),
        Pos2::new(pos.x + radius, pos.y),
        Pos2::new(pos.x, pos.y + w),
    ];
    let v_spike = vec![
        Pos2::new(pos.x, pos.y - radius),
        Pos2::new(pos.x + w, pos.y),
        Pos2::new(pos.x, pos.y + radius),
        Pos2::new(pos.x - w, pos.y),
    ];
    let col_spike = rgba(spike_rgb, alpha * 0.96);
    painter.add(Shape::convex_polygon(h_spike, col_spike, Stroke::NONE));
    painter.add(Shape::convex_polygon(v_spike, col_spike, Stroke::NONE));

    // Secondary shorter 45° diagonal spikes
    if diag_ratio > 0.05 {
        let d = radius * diag_ratio * 0.7071;
        let dw = (w * 0.78).max(0.42 * scale);
        let d1 = vec![
            Pos2::new(pos.x - d, pos.y - d),
            Pos2::new(pos.x + dw, pos.y - dw),
            Pos2::new(pos.x + d, pos.y + d),
            Pos2::new(pos.x - dw, pos.y + dw),
        ];
        let d2 = vec![
            Pos2::new(pos.x + d, pos.y - d),
            Pos2::new(pos.x + dw, pos.y + dw),
            Pos2::new(pos.x - d, pos.y + d),
            Pos2::new(pos.x - dw, pos.y - dw),
        ];
        let col_diag = rgba(halo_rgb, alpha * 0.78);
        painter.add(Shape::convex_polygon(d1, col_diag, Stroke::NONE));
        painter.add(Shape::convex_polygon(d2, col_diag, Stroke::NONE));
    }

    // Incandescent pure-white pinhole core
    painter.circle_filled(pos, (radius * 0.16).max(1.0 * scale), rgba([255, 255, 255], alpha));
}
