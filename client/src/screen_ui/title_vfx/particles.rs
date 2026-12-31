//! 3D foreshortened counter-orbiting comets and continuous rising motif
//! particles (golden sword sparks, flickering embers, drifting petals, and
//! celestial stardust) for the 60fps Title VFX engine.

use std::f32::consts::TAU;

use bevy_egui::egui::{Painter, Pos2, Shape, Stroke, Vec2};

use super::motif::{rgba, seed_f32, TitleMotif, TitlePalette};
use super::ornaments::paint_star_spark;

/// Paint either the back (`front_pass == false`) or front (`front_pass == true`)
/// half of the 3D foreshortened counter-orbiting luminous comets with light trails.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_orbiting_comets(
    painter: &Painter,
    center: Pos2,
    w: f32,
    h: f32,
    scale: f32,
    tier: u8,
    pal: &TitlePalette,
    t: f32,
    front_pass: bool,
) {
    if tier < 3 {
        return;
    }
    let comet_count = if tier >= 4 { 3 } else { 2 };
    let rx = w * 0.62;
    let ry = h * 0.64;
    let tilt = 0.16_f32;
    let (ct, st) = (tilt.cos(), tilt.sin());
    let orbit_pos = |angle: f32, dir_sign: f32| -> (Pos2, f32) {
        let lx = angle.cos() * rx;
        let ly = angle.sin() * ry * dir_sign;
        (
            Pos2::new(center.x + lx * ct - ly * st, center.y + lx * st + ly * ct),
            angle.sin(),
        )
    };

    for idx in 0..comet_count {
        let dir_sign = if idx % 2 == 0 { 1.0 } else { -1.0 };
        let speed = if idx == 2 { -2.35 } else { 1.95 * dir_sign };
        let phase = (idx as f32 / comet_count as f32) * TAU;
        let head_angle = t * speed + phase;
        let (head, depth) = orbit_pos(head_angle, dir_sign);
        let is_front = depth >= 0.0;
        if is_front != front_pass {
            continue;
        }
        let rgb = if idx % 2 == 0 { pal.sheen_rgb } else { pal.accent_rgb };
        let depth_scale = 0.78 + 0.34 * ((depth + 1.0) * 0.5);
        // Tapered 5-segment glowing tail
        let mut prev = head;
        for step in 1..=5 {
            let ta = head_angle - (step as f32) * 0.14 * speed.signum();
            let (tp, _) = orbit_pos(ta, dir_sign);
            let frac = 1.0 - step as f32 / 6.0;
            painter.line_segment(
                [prev, tp],
                Stroke::new((2.1 * frac * depth_scale) * scale, rgba(rgb, 0.58 * frac)),
            );
            prev = tp;
        }
        painter.circle_filled(head, 4.4 * depth_scale * scale, rgba(pal.aura_rgb, 0.30));
        painter.circle_filled(head, 2.0 * depth_scale * scale, rgba(rgb, 0.94));
        if tier >= 4 {
            paint_star_spark(painter, head, 3.8 * depth_scale * scale, rgba([255, 255, 255], 0.85));
        }
    }
}

/// Paint continuous rising motif-themed ambient particles (golden sword sparks,
/// flickering embers, drifting petals, or celestial stardust) with zero allocs.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_rising_particles(
    painter: &Painter,
    center: Pos2,
    w: f32,
    h: f32,
    scale: f32,
    tier: u8,
    motif: TitleMotif,
    pal: &TitlePalette,
    t: f32,
    seed: u32,
) {
    let count: u32 = match tier {
        0 => 0,
        1 => 3,
        2 => 6,
        3 => 10,
        _ => 15,
    };
    if count == 0 {
        return;
    }
    let span_x = w * 0.72;
    let rise_h = h * 1.45 + 14.0 * scale;
    for i in 0..count {
        let base_s = seed.wrapping_add(i.wrapping_mul(37));
        let life_period = 1.45 + seed_f32(base_s ^ 0x11) * 1.25;
        let phase = ((t / life_period) + seed_f32(base_s ^ 0x29)).fract();
        let x0 = (seed_f32(base_s ^ 0x43) - 0.5) * 2.0 * span_x;
        let sway = (t * (2.4 + seed_f32(base_s ^ 0x57) * 2.2) + i as f32).sin() * 5.5 * scale;
        let y_off = h * 0.36 - phase * rise_h;
        let pos = Pos2::new(center.x + x0 + sway, center.y + y_off);
        let alpha = (phase * 4.5).min(1.0) * (1.0 - phase).powf(1.25);
        let rgb = if i % 3 == 0 {
            pal.sheen_rgb
        } else if i % 3 == 1 {
            pal.aura_rgb
        } else {
            pal.accent_rgb
        };

        match motif {
            TitleMotif::SwordSovereign => {
                let len = (4.5 + (1.0 - phase) * 5.0) * scale;
                painter.line_segment(
                    [Pos2::new(pos.x, pos.y - len * 0.5), Pos2::new(pos.x, pos.y + len * 0.5)],
                    Stroke::new(1.15 * scale, rgba(rgb, alpha * 0.88)),
                );
                if i % 2 == 0 {
                    paint_star_spark(
                        painter,
                        pos,
                        2.4 * (1.0 - phase * 0.5) * scale,
                        rgba(pal.sheen_rgb, alpha * 0.92),
                    );
                }
            }
            TitleMotif::DragonFlame => {
                let r = (1.6 + (1.0 - phase) * 1.6) * scale;
                painter.circle_filled(pos, r * 2.1, rgba(pal.aura_rgb, alpha * 0.34));
                painter.circle_filled(pos, r, rgba(pal.accent_rgb, alpha * 0.92));
            }
            TitleMotif::JadeLotus => {
                let ang = t * 2.2 + i as f32 * 1.1;
                let d = Vec2::new(ang.cos(), ang.sin()) * (3.0 * scale);
                let p = Vec2::new(-d.y, d.x) * 0.52;
                let pts = vec![pos + d, pos + p, pos - d, pos - p];
                painter.add(Shape::convex_polygon(pts, rgba(rgb, alpha * 0.85), Stroke::NONE));
            }
            _ => {
                let r = (1.8 + (1.0 - phase) * 1.4) * scale;
                paint_star_spark(painter, pos, r * 1.35, rgba(rgb, alpha * 0.88));
            }
        }
    }
}
