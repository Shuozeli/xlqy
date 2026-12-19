//! 60fps arc-length-parameterized rounded-rect perimeter chasing light,
//! prismatic mythic hue-cycling, 45° foil sheen sweep, and rising slot sparks.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy_egui::egui::{self, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

use super::{SlotAuraFlags, SlotAuraTier};

/// Paint the soft breathing inner aura glow BEHIND the item icon so the icon
/// art stays 100% razor-sharp while radiating rarity energy from within.
pub fn paint_slot_aura_back(
    ui: &egui::Ui,
    rect: Rect,
    corner_radius: f32,
    scale: f32,
    tier: SlotAuraTier,
    flags: SlotAuraFlags,
    phase_seed: f32,
) {
    if tier == SlotAuraTier::None {
        return;
    }
    let now = ui.ctx().input(|i| i.time);
    if tier.is_animated() {
        ui.ctx().request_repaint();
    }
    let t = now as f32;
    let pulse = 0.78 + 0.22 * (t * 2.8 + phase_seed * TAU).sin();
    let cr = CornerRadius::same(corner_radius.round().clamp(0.0, 255.0) as u8);
    let painter = ui.painter();

    let (base_rgb, accent_rgb, inner_alpha) = match tier {
        SlotAuraTier::None => return,
        SlotAuraTier::Treasure => ([68, 168, 255], [146, 224, 255], 0.10 * pulse),
        SlotAuraTier::Immortal => ([182, 102, 255], [234, 178, 255], 0.16 * pulse),
        SlotAuraTier::Divine => ([255, 186, 48], [255, 118, 36], 0.21 * pulse),
        SlotAuraTier::MythicPet => {
            let p1 = prismatic_rgb(t * 0.55 + phase_seed);
            let p2 = prismatic_rgb(t * 0.55 + phase_seed + 0.35);
            (p1, p2, 0.23 * pulse)
        }
    };

    // Soft outer slot halo bleed (1.5px around the cell)
    if tier >= SlotAuraTier::Immortal {
        painter.rect_stroke(
            rect.expand(0.9 * scale),
            CornerRadius::same((corner_radius + 1.0).round().clamp(0.0, 255.0) as u8),
            Stroke::new(2.2 * scale, rgba(base_rgb, inner_alpha * 0.85)),
            StrokeKind::Inside,
        );
    }

    // Layered inner luminous wash (bottom-heavy jewel glow like DNF epic slots)
    painter.rect_filled(rect.shrink(1.0 * scale), cr, rgba(base_rgb, inner_alpha * 0.65));
    let glow_center = Pos2::new(rect.center().x, rect.bottom() - rect.height() * 0.28);
    let r_glow = rect.width().min(rect.height()) * 0.44;
    painter.circle_filled(glow_center, r_glow, rgba(accent_rgb, inner_alpha * 0.62));
    if flags.enchanted {
        painter.circle_filled(
            Pos2::new(rect.right() - 6.0 * scale, rect.bottom() - 6.0 * scale),
            7.0 * scale,
            rgba([82, 232, 255], 0.20 * pulse),
        );
    }
}

/// Paint the iconic MMO chasing-light perimeter comets (`绕框流光`), metallic
/// 45° diagonal sheen sweep, and rising corner sparkles OVER the slot border.
pub fn paint_slot_aura_front(
    ui: &egui::Ui,
    rect: Rect,
    corner_radius: f32,
    scale: f32,
    tier: SlotAuraTier,
    flags: SlotAuraFlags,
    phase_seed: f32,
) {
    if tier == SlotAuraTier::None {
        return;
    }
    let now = ui.ctx().input(|i| i.time);
    if tier.is_animated() {
        ui.ctx().request_repaint();
    }
    let t = now as f32;
    let painter = ui.painter();
    let r = corner_radius.min(rect.width() * 0.45).min(rect.height() * 0.45);
    let border_rect = rect.shrink(0.6 * scale);
    let cr = CornerRadius::same(r.round().clamp(0.0, 255.0) as u8);
    let pulse = 0.80 + 0.20 * (t * 3.0 + phase_seed * TAU).sin();

    // 1. Base luminous metallic rim
    let base_rim_rgb = match tier {
        SlotAuraTier::None => return,
        SlotAuraTier::Treasure => [86, 184, 255],
        SlotAuraTier::Immortal => [196, 124, 255],
        SlotAuraTier::Divine => [255, 198, 66],
        SlotAuraTier::MythicPet => prismatic_rgb(t * 0.55 + phase_seed),
    };
    let rim_alpha = match tier {
        SlotAuraTier::Treasure => 0.58 * pulse,
        SlotAuraTier::Immortal => 0.72 * pulse,
        SlotAuraTier::Divine => 0.88 * pulse,
        SlotAuraTier::MythicPet => 0.92 * pulse,
        SlotAuraTier::None => 0.0,
    };
    painter.rect_stroke(
        border_rect,
        cr,
        Stroke::new((if tier >= SlotAuraTier::Divine { 1.35 } else { 1.05 }) * scale, rgba(base_rim_rgb, rim_alpha)),
        StrokeKind::Inside,
    );

    if tier == SlotAuraTier::Treasure {
        // Calm subtle corner specular accents only — zero chasing clutter.
        paint_corner_pips(painter, border_rect, scale, [190, 236, 255], 0.55 * pulse);
        return;
    }

    // 2. Subtle clipped 45° diagonal metallic foil sheen sweep for Divine & MythicPet
    if tier >= SlotAuraTier::Divine {
        let sheen_rgb = if tier == SlotAuraTier::MythicPet {
            prismatic_rgb(t * 0.55 + phase_seed + 0.18)
        } else {
            [255, 248, 206]
        };
        paint_diagonal_foil_sheen(painter, border_rect.shrink(1.0 * scale), scale, sheen_rgb, t + phase_seed * 2.6);
    }

    // 3. Iconic Chasing Perimeter Light Comets (`绕框跑马炫光`)
    let (comet_count, speed, tail_frac) = match tier {
        SlotAuraTier::Immortal => (1usize, 0.44_f32, 0.28_f32),
        SlotAuraTier::Divine => (2usize, 0.58_f32, 0.31_f32),
        SlotAuraTier::MythicPet => (2usize, 0.66_f32, 0.35_f32),
        _ => (0, 0.0, 0.0),
    };
    const SEGMENTS: usize = 16;
    for c_idx in 0..comet_count {
        let offset = c_idx as f32 / comet_count as f32;
        let head_u = (t * speed + phase_seed + offset).rem_euclid(1.0);
        let (trail_rgb, hot_rgb) = comet_colors(tier, flags, c_idx, t, phase_seed);

        let mut prev = perimeter_point(border_rect, r, head_u);
        for step in 1..=SEGMENTS {
            let frac = step as f32 / SEGMENTS as f32;
            let u = (head_u - frac * tail_frac).rem_euclid(1.0);
            let cur = perimeter_point(border_rect, r, u);
            let falloff = (1.0 - frac).powf(1.38);

            // Outer soft additive-style bloom trail
            painter.line_segment(
                [prev, cur],
                Stroke::new((3.8 * falloff + 0.6) * scale, rgba(trail_rgb, 0.42 * falloff)),
            );
            // Crisp bright inner plasma core
            painter.line_segment(
                [prev, cur],
                Stroke::new((1.85 * falloff + 0.4) * scale, rgba(hot_rgb, 0.98 * falloff)),
            );
            prev = cur;
        }

        // White-hot comet head + soft bloom + 4-point star glint!
        let head_pos = perimeter_point(border_rect, r, head_u);
        painter.circle_filled(head_pos, 4.2 * scale, rgba(trail_rgb, 0.42));
        painter.circle_filled(head_pos, 1.7 * scale, rgba([255, 255, 255], 0.98));
        let star_r = (if tier >= SlotAuraTier::Divine { 4.1 } else { 2.9 })
            * (if flags.god_roll { 1.18 } else { 1.0 })
            * scale;
        paint_star4(painter, head_pos, star_r, rgba(hot_rgb, 0.98));
    }

    // 4. Tiny rising gold embers / mystic starlight sparks near the slot rim
    if tier >= SlotAuraTier::Divine {
        let spark_count: u32 = if tier == SlotAuraTier::MythicPet || flags.god_roll { 3 } else { 2 };
        for i in 0..spark_count {
            let p = ((t * (0.72 + i as f32 * 0.19) + phase_seed + i as f32 * 0.37)).fract();
            let sx = border_rect.left() + (0.18 + ((i as f32 * 0.34 + phase_seed * 0.5).fract()) * 0.64) * border_rect.width();
            let sy = border_rect.bottom() - (0.15 + p * 0.88) * border_rect.height();
            let a = (p * 4.0).min(1.0) * (1.0 - p).powf(1.2) * 0.85;
            let col = if tier == SlotAuraTier::MythicPet {
                rgba(prismatic_rgb(t * 0.8 + i as f32 * 0.3), a)
            } else if flags.enchanted && i == 1 {
                rgba([116, 242, 255], a)
            } else {
                rgba([255, 238, 152], a)
            };
            paint_star4(painter, Pos2::new(sx, sy), (1.7 + (1.0 - p) * 1.1) * scale, col);
        }
    }
}

fn comet_colors(
    tier: SlotAuraTier,
    flags: SlotAuraFlags,
    c_idx: usize,
    t: f32,
    phase_seed: f32,
) -> ([u8; 3], [u8; 3]) {
    match tier {
        SlotAuraTier::MythicPet => {
            let hue_a = t * 0.55 + phase_seed + c_idx as f32 * 0.45;
            let trail = prismatic_rgb(hue_a);
            let hot = [
                trail[0].saturating_add(70),
                trail[1].saturating_add(70),
                trail[2].saturating_add(70),
            ];
            (trail, hot)
        }
        SlotAuraTier::Divine => {
            if c_idx == 1 && flags.enchanted {
                ([68, 224, 255], [220, 252, 255])
            } else if c_idx == 1 {
                ([255, 134, 38], [255, 242, 176])
            } else {
                ([255, 202, 54], [255, 252, 218])
            }
        }
        SlotAuraTier::Immortal => ([188, 108, 255], [244, 216, 255]),
        _ => ([112, 198, 255], [220, 246, 255]),
    }
}

/// Smooth imperial-gold ↔ rose-magenta ↔ celestial-cyan mythic palette cycle
/// (rich saturated Xianxia tones — never harsh neon green).
fn prismatic_rgb(u: f32) -> [u8; 3] {
    let stops: [[f32; 3]; 4] = [
        [255.0, 206.0, 74.0],  // imperial gold
        [255.0, 104.0, 188.0], // rose-magenta lotus
        [168.0, 118.0, 255.0], // celestial violet
        [76.0, 234.0, 255.0],  // azure spirit cyan
    ];
    let p = u.rem_euclid(1.0) * stops.len() as f32;
    let idx = (p.floor() as usize) % stops.len();
    let next = (idx + 1) % stops.len();
    let f = p - p.floor();
    let mix = |k: usize| (stops[idx][k] + (stops[next][k] - stops[idx][k]) * f).round() as u8;
    [mix(0), mix(1), mix(2)]
}

/// True arc-length-parameterized point along a rounded rectangle's clockwise
/// perimeter (`u in [0.0, 1.0)`), guaranteeing silky-smooth constant linear
/// speed across both straight edges and rounded corners!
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

    // 1. Top edge (left -> right)
    if d <= top_len {
        return Pos2::new(rect.left() + r + d, rect.top());
    }
    d -= top_len;
    // 2. Top-right corner arc (-PI/2 -> 0)
    if d <= arc_len && r > 0.0 {
        let a = -FRAC_PI_2 + (d / arc_len) * FRAC_PI_2;
        return Pos2::new(rect.right() - r + a.cos() * r, rect.top() + r + a.sin() * r);
    }
    d -= arc_len;
    // 3. Right edge (top -> bottom)
    if d <= side_len {
        return Pos2::new(rect.right(), rect.top() + r + d);
    }
    d -= side_len;
    // 4. Bottom-right corner arc (0 -> PI/2)
    if d <= arc_len && r > 0.0 {
        let a = (d / arc_len) * FRAC_PI_2;
        return Pos2::new(rect.right() - r + a.cos() * r, rect.bottom() - r + a.sin() * r);
    }
    d -= arc_len;
    // 5. Bottom edge (right -> left)
    if d <= top_len {
        return Pos2::new(rect.right() - r - d, rect.bottom());
    }
    d -= top_len;
    // 6. Bottom-left corner arc (PI/2 -> PI)
    if d <= arc_len && r > 0.0 {
        let a = FRAC_PI_2 + (d / arc_len) * FRAC_PI_2;
        return Pos2::new(rect.left() + r + a.cos() * r, rect.bottom() - r + a.sin() * r);
    }
    d -= arc_len;
    // 7. Left edge (bottom -> top)
    if d <= side_len {
        return Pos2::new(rect.left(), rect.bottom() - r - d);
    }
    d -= side_len;
    // 8. Top-left corner arc (PI -> 3*PI/2)
    if r > 0.0 {
        let a = PI + (d / arc_len.max(1e-4)).clamp(0.0, 1.0) * FRAC_PI_2;
        Pos2::new(rect.left() + r + a.cos() * r, rect.top() + r + a.sin() * r)
    } else {
        rect.left_top()
    }
}

fn paint_diagonal_foil_sheen(painter: &Painter, rect: Rect, scale: f32, rgb: [u8; 3], t: f32) {
    let u = (t / 2.65).fract();
    if u > 0.34 {
        return;
    }
    let prog = u / 0.34;
    let band = 8.5 * scale;
    let skew = rect.height() * 0.45;
    let cx = rect.left() - band + prog * (rect.width() + band * 2.0);
    let tl = (cx - band * 0.5 + skew).clamp(rect.left(), rect.right());
    let tr = (cx + band * 0.5 + skew).clamp(rect.left(), rect.right());
    let bl = (cx - band * 0.5 - skew).clamp(rect.left(), rect.right());
    let br = (cx + band * 0.5 - skew).clamp(rect.left(), rect.right());
    if tr <= tl + 0.8 && br <= bl + 0.8 {
        return;
    }
    let alpha = (prog * 3.2).min(1.0) * ((1.0 - prog) * 3.2).min(1.0) * 0.20;
    let pts = vec![
        Pos2::new(tl, rect.top()),
        Pos2::new(tr, rect.top()),
        Pos2::new(br, rect.bottom()),
        Pos2::new(bl, rect.bottom()),
    ];
    painter.add(Shape::convex_polygon(pts, rgba(rgb, alpha), Stroke::NONE));
}

fn paint_corner_pips(painter: &Painter, rect: Rect, scale: f32, rgb: [u8; 3], alpha: f32) {
    let col = rgba(rgb, alpha);
    let len = 4.0 * scale;
    let st = Stroke::new(1.1 * scale, col);
    for (p, dx, dy) in [
        (rect.left_top(), len, len),
        (rect.right_top(), -len, len),
        (rect.left_bottom(), len, -len),
        (rect.right_bottom(), -len, -len),
    ] {
        painter.line_segment([p, Pos2::new(p.x + dx, p.y)], st);
        painter.line_segment([p, Pos2::new(p.x, p.y + dy)], st);
    }
}

fn paint_star4(painter: &Painter, pos: Pos2, r: f32, color: Color32) {
    if r <= 0.4 || color.a() == 0 {
        return;
    }
    let i = r * 0.28;
    let pts = vec![
        Pos2::new(pos.x, pos.y - r),
        Pos2::new(pos.x + i, pos.y - i),
        Pos2::new(pos.x + r, pos.y),
        Pos2::new(pos.x + i, pos.y + i),
        Pos2::new(pos.x, pos.y + r),
        Pos2::new(pos.x - i, pos.y + i),
        Pos2::new(pos.x - r, pos.y),
        Pos2::new(pos.x - i, pos.y - i),
    ];
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

fn rgba(rgb: [u8; 3], alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        rgb[0],
        rgb[1],
        rgb[2],
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}
