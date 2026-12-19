//! Geometric Xianxia ornaments for the 60fps Title VFX engine:
//! rotating Bagua/starburst mandalas, crossed flying swords, flickering
//! dragon-flame crowns, dual cosmic spirit orbits, blooming lotus petals,
//! multi-feather sovereign wings, auspicious cloud scrolls, and motif particles.

use std::f32::consts::TAU;

use bevy_egui::egui::{Color32, Painter, Pos2, Shape, Stroke, Vec2};

use super::motif::{rgba, TitleMotif, TitlePalette};

/// Draw a filled 2D ellipse via a smooth N-gon (used for soft volumetric halos).
pub(crate) fn paint_ellipse_filled(
    painter: &Painter,
    center: Pos2,
    rx: f32,
    ry: f32,
    color: Color32,
    steps: usize,
) {
    if color.a() == 0 || rx <= 0.5 || ry <= 0.5 {
        return;
    }
    let pts: Vec<Pos2> = (0..steps)
        .map(|i| {
            let a = (i as f32 / steps as f32) * TAU;
            Pos2::new(center.x + a.cos() * rx, center.y + a.sin() * ry)
        })
        .collect();
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

/// Draw a stroked tilted ellipse (used for cosmic spirit rings and ground auras).
pub(crate) fn paint_tilted_orbit(
    painter: &Painter,
    center: Pos2,
    rx: f32,
    ry: f32,
    tilt_rad: f32,
    stroke: Stroke,
    steps: usize,
) {
    let (ct, st) = (tilt_rad.cos(), tilt_rad.sin());
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = (i as f32 / steps as f32) * TAU;
            let lx = a.cos() * rx;
            let ly = a.sin() * ry;
            Pos2::new(center.x + lx * ct - ly * st, center.y + lx * st + ly * ct)
        })
        .collect();
    painter.add(Shape::line(pts, stroke));
}

/// Draw a crisp 4-point celestial star spark.
pub(crate) fn paint_star_spark(painter: &Painter, pos: Pos2, r: f32, color: Color32) {
    if r <= 0.4 || color.a() == 0 {
        return;
    }
    let inner = r * 0.28;
    let pts = vec![
        Pos2::new(pos.x, pos.y - r),
        Pos2::new(pos.x + inner, pos.y - inner),
        Pos2::new(pos.x + r, pos.y),
        Pos2::new(pos.x + inner, pos.y + inner),
        Pos2::new(pos.x, pos.y + r),
        Pos2::new(pos.x - inner, pos.y + inner),
        Pos2::new(pos.x - r, pos.y),
        Pos2::new(pos.x - inner, pos.y - inner),
    ];
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

/// Draw a small diamond gem stud.
pub(crate) fn paint_diamond(painter: &Painter, pos: Pos2, rx: f32, ry: f32, fill: Color32, edge: Color32) {
    let pts = vec![
        Pos2::new(pos.x, pos.y - ry),
        Pos2::new(pos.x + rx, pos.y),
        Pos2::new(pos.x, pos.y + ry),
        Pos2::new(pos.x - rx, pos.y),
    ];
    painter.add(Shape::convex_polygon(pts, fill, Stroke::new((rx * 0.28).max(0.6), edge)));
}

/// Paint the central rotating celestial mandala / sword cross / flame crown /
/// spirit orbits / lotus bloom behind the scroll plaque.
pub(crate) fn paint_back_mandala(
    painter: &Painter,
    center: Pos2,
    w: f32,
    h: f32,
    scale: f32,
    tier: u8,
    motif: TitleMotif,
    pal: &TitlePalette,
    t: f32,
) {
    if tier < 2 {
        return;
    }
    let pulse = 0.84 + 0.16 * (t * 3.1).sin();

    match motif {
        TitleMotif::SwordSovereign => {
            // Rotating imperial Bagua octagon + 8 golden sunburst rays + crossed flying swords.
            let r_outer = h * 1.18;
            let r_inner = h * 0.86;
            let rot = t * 0.65;
            let ring_pts: Vec<Pos2> = (0..=8)
                .map(|i| {
                    let a = rot + (i as f32 / 8.0) * TAU;
                    Pos2::new(center.x + a.cos() * r_outer, center.y + a.sin() * r_outer * 0.82)
                })
                .collect();
            painter.add(Shape::line(ring_pts, Stroke::new(1.3 * scale, rgba(pal.aura_rgb, 0.56 * pulse))));

            let inner_rot = -t * 1.05;
            for i in 0..8 {
                let a = inner_rot + (i as f32 / 8.0) * TAU;
                let p0 = Pos2::new(center.x + a.cos() * r_inner * 0.65, center.y + a.sin() * r_inner * 0.52);
                let p1 = Pos2::new(center.x + a.cos() * (r_outer * 1.24), center.y + a.sin() * (r_outer * 1.0));
                painter.line_segment([p0, p1], Stroke::new(1.15 * scale, rgba(pal.sheen_rgb, 0.42 * pulse)));
                paint_diamond(
                    painter,
                    Pos2::new(center.x + a.cos() * r_outer, center.y + a.sin() * r_outer * 0.82),
                    2.2 * scale,
                    2.2 * scale,
                    rgba(pal.sheen_rgb, 0.78 * pulse),
                    rgba(pal.aura_rgb, 0.9),
                );
            }
            // Crossed celestial flying-sword blades behind the plaque.
            for &sign in &[-1.0_f32, 1.0] {
                let ang = sign * 0.46 + (t * 2.1).sin() * 0.03 * sign;
                let dir = Vec2::new(ang.cos(), ang.sin());
                let perp = Vec2::new(-dir.y, dir.x);
                let half_len = w * 0.44 + 14.0 * scale;
                let tip = center + dir * half_len;
                let hilt = center - dir * (half_len * 0.78);
                let blade = vec![
                    tip,
                    center + dir * (half_len * 0.25) + perp * (3.2 * scale),
                    hilt + perp * (1.8 * scale),
                    hilt - perp * (1.8 * scale),
                    center + dir * (half_len * 0.25) - perp * (3.2 * scale),
                ];
                painter.add(Shape::convex_polygon(
                    blade,
                    rgba(pal.aura_rgb, 0.38 * pulse),
                    Stroke::new(0.9 * scale, rgba(pal.sheen_rgb, 0.72 * pulse)),
                ));
                // Luminous sword center spine
                painter.line_segment([hilt, tip], Stroke::new(1.0 * scale, rgba(pal.sheen_rgb, 0.68)));
            }
        }
        TitleMotif::DragonFlame => {
            // Blazing solar flame halo + flickering volcanic crown spikes above & below.
            let spikes = if tier >= 4 { 12 } else { 8 };
            for i in 0..spikes {
                let frac = (i as f32 + 0.5) / spikes as f32;
                let x_off = (frac - 0.5) * (w * 0.95);
                let flick = (t * 6.5 + i as f32 * 1.37).sin() * 0.35 + 0.65;
                let arch = 1.0 - ((frac - 0.5) * 1.9).powi(2).min(0.85);
                let flame_h = (9.0 + 13.0 * arch * flick) * scale;
                let base_y = center.y - h * 0.44;
                let sway = (t * 5.2 + i as f32 * 2.1).cos() * 2.8 * scale;
                let pts = vec![
                    Pos2::new(center.x + x_off - 4.2 * scale, base_y),
                    Pos2::new(center.x + x_off + sway, base_y - flame_h),
                    Pos2::new(center.x + x_off + 4.2 * scale, base_y),
                ];
                painter.add(Shape::convex_polygon(pts, rgba(pal.aura_rgb, 0.52 * flick), Stroke::NONE));
                let core = vec![
                    Pos2::new(center.x + x_off - 2.0 * scale, base_y),
                    Pos2::new(center.x + x_off + sway * 0.7, base_y - flame_h * 0.65),
                    Pos2::new(center.x + x_off + 2.0 * scale, base_y),
                ];
                painter.add(Shape::convex_polygon(core, rgba(pal.accent_rgb, 0.72 * flick), Stroke::NONE));
            }
            paint_tilted_orbit(painter, center, w * 0.58, h * 0.88, (t * 0.4).sin() * 0.12, Stroke::new(1.2 * scale, rgba(pal.accent_rgb, 0.45 * pulse)), 32);
        }
        TitleMotif::CelestialBeast => {
            let tilt = 0.28 + (t * 0.5).sin() * 0.06;
            paint_tilted_orbit(painter, center, w * 0.64, h * 0.84, tilt, Stroke::new(1.3 * scale, rgba(pal.accent_rgb, 0.58 * pulse)), 36);
            paint_tilted_orbit(painter, center, w * 0.64, h * 0.84, -tilt, Stroke::new(1.3 * scale, rgba(pal.aura_rgb, 0.62 * pulse)), 36);
            for i in 0..6 {
                let a = t * 1.1 + (i as f32 / 6.0) * TAU;
                let p = Pos2::new(center.x + a.cos() * (w * 0.54), center.y + a.sin() * (h * 0.74));
                paint_star_spark(painter, p, (2.6 + (t * 4.0 + i as f32).sin().abs() * 1.4) * scale, rgba(pal.accent_rgb, 0.85));
            }
        }
        TitleMotif::JadeLotus => {
            let rot = t * 0.35;
            paint_tilted_orbit(painter, center, h * 1.38, h * 0.86, 0.0, Stroke::new(1.0 * scale, rgba(pal.accent_rgb, 0.44 * pulse)), 28);
            for i in 0..8 {
                let a = rot + (i as f32 / 8.0) * TAU;
                let dir = Vec2::new(a.cos(), a.sin() * 0.76);
                let perp = Vec2::new(-dir.y, dir.x);
                let len = h * 1.18 * pulse;
                let pts = vec![center, center + dir * (len * 0.58) + perp * (4.8 * scale), center + dir * len, center + dir * (len * 0.58) - perp * (4.8 * scale)];
                painter.add(Shape::convex_polygon(pts, rgba(pal.aura_rgb, 0.30), Stroke::new(0.8 * scale, rgba(pal.sheen_rgb, 0.56))));
            }
        }
        TitleMotif::ImmortalCloud | TitleMotif::ImperialWealth | TitleMotif::AzureCrystal => {
            let r = h * (if tier >= 3 { 1.02 } else { 0.82 });
            paint_tilted_orbit(painter, center, r * 1.35, r * 0.78, 0.0, Stroke::new(1.0 * scale, rgba(pal.aura_rgb, 0.42 * pulse)), 28);
            if tier >= 3 {
                for i in 0..6 {
                    let a = -t * 0.8 + (i as f32 / 6.0) * TAU;
                    let p = Pos2::new(center.x + a.cos() * r * 1.35, center.y + a.sin() * r * 0.78);
                    paint_diamond(painter, p, 2.0 * scale, 2.0 * scale, rgba(pal.sheen_rgb, 0.72), rgba(pal.aura_rgb, 0.85));
                }
            }
        }
        TitleMotif::CloudJade => {}
    }
}

/// Paint ornate left & right wing / cloud-scroll / flame-finial crests flanking
/// the title scroll plaque.
pub(crate) fn paint_side_wings(
    painter: &Painter,
    center: Pos2,
    w: f32,
    h: f32,
    scale: f32,
    tier: u8,
    motif: TitleMotif,
    pal: &TitlePalette,
    t: f32,
) {
    let half_w = w * 0.5;
    for &side in &[-1.0_f32, 1.0] {
        let base_x = center.x + side * (half_w - 3.0 * scale);
        match tier {
            4.. => {
                // Sovereign 3-layered sweeping phoenix / dragon / sword wings with animated flutter!
                let layers: [(f32, f32, f32, f32); 3] = [
                    (-6.0, 26.0, -11.5, 0.92), // upper soaring plume
                    (0.0, 22.0, -2.5, 0.84),   // mid sovereign blade
                    (5.5, 16.5, 6.0, 0.72),    // lower tail feather
                ];
                for (idx, &(y0, reach, lift, alpha)) in layers.iter().enumerate() {
                    let flutter = (t * 3.8 + idx as f32 * 0.95).sin() * 1.8 * scale;
                    let tip_x = base_x + side * reach * scale;
                    let tip_y = center.y + (lift * scale) + flutter;
                    let mid_x = base_x + side * (reach * 0.52) * scale;
                    let pts = vec![
                        Pos2::new(base_x, center.y + (y0 - 2.6) * scale),
                        Pos2::new(mid_x, center.y + (y0 + lift * 0.42 - 3.0) * scale + flutter * 0.4),
                        Pos2::new(tip_x, tip_y),
                        Pos2::new(mid_x, center.y + (y0 + lift * 0.42 + 2.2) * scale + flutter * 0.4),
                        Pos2::new(base_x, center.y + (y0 + 2.6) * scale),
                    ];
                    let fill_rgb = if idx == 0 {
                        pal.aura_rgb
                    } else if idx == 1 {
                        pal.accent_rgb
                    } else {
                        pal.aura_rgb
                    };
                    painter.add(Shape::convex_polygon(
                        pts,
                        rgba(fill_rgb, alpha * 0.68),
                        Stroke::new(1.05 * scale, rgba(pal.sheen_rgb, alpha * 0.92)),
                    ));
                    // Glowing spark bead at the outer wing tip
                    if idx == 0 || (motif == TitleMotif::DragonFlame && idx == 1) {
                        paint_star_spark(
                            painter,
                            Pos2::new(tip_x, tip_y),
                            (2.8 + (t * 5.0 + idx as f32).sin().abs() * 1.4) * scale,
                            rgba(pal.sheen_rgb, 0.9),
                        );
                    }
                }
            }
            3 => {
                // Immortal twin-curl auspicious Xianxia cloud wings (`祥云仙翼`) + pearl inlay.
                let flutter = (t * 2.8).sin() * 1.2 * scale;
                let upper = vec![
                    Pos2::new(base_x, center.y - 5.5 * scale),
                    Pos2::new(base_x + side * 11.0 * scale, center.y - 8.5 * scale + flutter),
                    Pos2::new(base_x + side * 18.0 * scale, center.y - 3.5 * scale + flutter),
                    Pos2::new(base_x + side * 9.0 * scale, center.y - 0.5 * scale),
                ];
                let lower = vec![
                    Pos2::new(base_x, center.y + 1.0 * scale),
                    Pos2::new(base_x + side * 14.5 * scale, center.y + 2.5 * scale - flutter * 0.6),
                    Pos2::new(base_x + side * 9.5 * scale, center.y + 6.5 * scale - flutter * 0.4),
                    Pos2::new(base_x, center.y + 5.5 * scale),
                ];
                painter.add(Shape::convex_polygon(
                    upper,
                    rgba(pal.aura_rgb, 0.56),
                    Stroke::new(1.0 * scale, pal.border_inner),
                ));
                painter.add(Shape::convex_polygon(
                    lower,
                    rgba(pal.accent_rgb, 0.48),
                    Stroke::new(0.9 * scale, pal.border_outer),
                ));
                paint_diamond(
                    painter,
                    Pos2::new(base_x + side * 4.5 * scale, center.y),
                    2.6 * scale,
                    2.6 * scale,
                    pal.border_inner,
                    pal.border_outer,
                );
            }
            2 => {
                // Treasure sapphire/gold crystalline spear finials.
                let spear = vec![
                    Pos2::new(base_x, center.y - 4.8 * scale),
                    Pos2::new(base_x + side * 13.0 * scale, center.y),
                    Pos2::new(base_x, center.y + 4.8 * scale),
                ];
                painter.add(Shape::convex_polygon(
                    spear,
                    rgba(pal.aura_rgb, 0.52),
                    Stroke::new(1.0 * scale, pal.border_inner),
                ));
                paint_diamond(
                    painter,
                    Pos2::new(base_x + side * 2.5 * scale, center.y),
                    2.1 * scale,
                    2.1 * scale,
                    pal.border_inner,
                    pal.border_outer,
                );
            }
            1 => {
                // Spirit jade-leaf finials.
                let leaf = vec![
                    Pos2::new(base_x, center.y - 3.5 * scale),
                    Pos2::new(base_x + side * 8.5 * scale, center.y),
                    Pos2::new(base_x, center.y + 3.5 * scale),
                ];
                painter.add(Shape::convex_polygon(
                    leaf,
                    rgba(pal.aura_rgb, 0.45),
                    Stroke::new(0.9 * scale, pal.border_outer),
                ));
            }
            _ => {
                // Mortal subtle silver studs.
                paint_diamond(
                    painter,
                    Pos2::new(base_x + side * 2.5 * scale, center.y),
                    1.9 * scale,
                    1.9 * scale,
                    pal.border_inner,
                    pal.border_outer,
                );
            }
        }
    }
    // Top & bottom central imperial jewel crown for Tier >= 3.
    if tier >= 3 {
        let crown_r = (if tier >= 4 { 3.6 } else { 2.8 }) * scale;
        let top_p = Pos2::new(center.x, center.y - h * 0.5);
        let bot_p = Pos2::new(center.x, center.y + h * 0.5);
        paint_diamond(painter, top_p, crown_r * 1.25, crown_r, pal.border_inner, pal.border_outer);
        if tier >= 4 {
            paint_star_spark(painter, top_p, crown_r * 1.45, rgba(pal.sheen_rgb, 0.85));
            paint_diamond(painter, bot_p, crown_r * 0.9, crown_r * 0.78, pal.border_outer, pal.border_inner);
        }
    }
}
