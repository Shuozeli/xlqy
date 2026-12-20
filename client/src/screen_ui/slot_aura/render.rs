//! Authentic Web-Legend (网页传奇 / 蓝月传奇 / 传奇霸业) 60fps Equipment Slot Glow:
//!
//! 1. Clipped Interior Molten Forge Glow + Slowly Rotating Golden Sun-Rays (ZERO outside bleed!)
//! 2. Forged 24K Gilded Frame + Beveled Corner Brackets (`鎏金包角`)
//! 3. Twin Continuous Molten-Gold Perimeter Runners (`双轨游龙流光边`, 32 smooth segments, 4-layer bloom)
//! 4. Iconic 45° Dual-Band Metallic Specular Gloss Sweep (`双道金属斜扫刀光`)
//! 5. Synchronized 4-Corner 8-Ray Needle Lens Flares (`四角锐利星芒`) + Clipped Rising Embers

use std::f32::consts::TAU;

use bevy_egui::egui::{self, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind};

use super::geometry::{
    paint_conic_rays, paint_gilded_corners, paint_legend_diagonal_sweep, paint_needle_flare,
    perimeter_point, rgba,
};
use super::{SlotAuraFlags, SlotAuraTier};

/// Paint the strictly-clipped interior golden/prismatic forge glow and slowly
/// rotating conic holy rays BEHIND the item icon.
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
    let pulse = 0.82 + 0.18 * (t * 3.1 + phase_seed * TAU).sin();
    let inner = rect.shrink(0.9 * scale);
    let cr = CornerRadius::same(corner_radius.round().clamp(0.0, 255.0) as u8);
    let clipped = ui.painter().with_clip_rect(ui.clip_rect().intersect(inner));

    let (base_rgb, ray_rgb, wash_a, ray_count, ray_a) = match tier {
        SlotAuraTier::None => return,
        SlotAuraTier::Treasure => ([42, 138, 242], [130, 214, 255], 0.13 * pulse, 0usize, 0.0),
        SlotAuraTier::Immortal => ([158, 72, 245], [224, 166, 255], 0.19 * pulse, 6, 0.11 * pulse),
        SlotAuraTier::Divine => ([238, 152, 18], [255, 224, 96], 0.25 * pulse, 8, 0.16 * pulse),
        SlotAuraTier::MythicPet => {
            let p1 = prismatic_rgb(t * 0.48 + phase_seed);
            let p2 = prismatic_rgb(t * 0.48 + phase_seed + 0.28);
            (p1, p2, 0.26 * pulse, 8, 0.17 * pulse)
        }
    };

    // 1. Rich warm dark-gold / violet / sapphire interior fill (strictly inside slot!)
    clipped.rect_filled(inner, cr, rgba(base_rgb, wash_a * 0.62));

    // 2. Classic Web-Legend slowly spinning conic holy light rays behind the item
    if ray_count > 0 {
        paint_conic_rays(&clipped, inner, t + phase_seed * 4.0, ray_count, ray_rgb, ray_a);
    }

    // 3. Soft radial center-bottom forge glow (strictly clipped — NEVER pokes outside!)
    let forge_c = Pos2::new(inner.center().x, inner.bottom() - inner.height() * 0.22);
    let forge_r = inner.width().min(inner.height()) * 0.46;
    clipped.circle_filled(forge_c, forge_r, rgba(ray_rgb, wash_a * 0.52));

    // 4. Luminous inner bevel ring hugging the border interior
    clipped.rect_stroke(
        inner.shrink(1.0 * scale),
        cr,
        Stroke::new(2.6 * scale, rgba(ray_rgb, wash_a * 0.72)),
        StrokeKind::Inside,
    );

    if flags.enchanted {
        clipped.circle_filled(
            Pos2::new(inner.right() - 5.5 * scale, inner.bottom() - 5.5 * scale),
            7.5 * scale,
            rgba([78, 236, 255], 0.26 * pulse),
        );
    }
}

/// Paint the iconic Web-Legend (网页传奇) 45° dual-band golden sheen sweep,
/// forged gilded corner frame, continuous liquid-gold perimeter runners, and
/// razor 8-ray corner needle flares OVER the slot.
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
    let pulse = 0.82 + 0.18 * (t * 3.2 + phase_seed * TAU).sin();
    let r = corner_radius.min(rect.width() * 0.45).min(rect.height() * 0.45);
    let border_rect = rect.shrink(0.55 * scale);
    let inner_clip_rect = border_rect.shrink(1.15 * scale);
    let cr = CornerRadius::same(r.round().clamp(0.0, 255.0) as u8);

    // Strictly respect parent ScrollArea clip while keeping tight perimeter glow unclipped
    let outer_clip = ui.clip_rect().intersect(rect.expand(4.5 * scale));
    let inner_clip = ui.clip_rect().intersect(inner_clip_rect);
    let painter = ui.painter().with_clip_rect(outer_clip);
    let clipped = ui.painter().with_clip_rect(inner_clip);

    // 1. Clipped 45° Web-Legend Metallic Diagonal Specular Sweep (`双道斜扫刀光`)
    let sweep_prog = match tier {
        SlotAuraTier::Divine => paint_legend_diagonal_sweep(
            &clipped,
            inner_clip_rect,
            scale,
            [255, 174, 24],
            [255, 240, 152],
            t + phase_seed * 1.85,
            1.85,
            0.42,
            true,
            if flags.god_roll { 1.18 } else { 1.05 },
        ),
        SlotAuraTier::MythicPet => {
            let p_rgb = prismatic_rgb(t * 0.55 + phase_seed + 0.15);
            paint_legend_diagonal_sweep(
                &clipped,
                inner_clip_rect,
                scale,
                p_rgb,
                [255, 244, 198],
                t + phase_seed * 1.85,
                1.85,
                0.35,
                true,
                1.08,
            )
        }
        SlotAuraTier::Immortal => paint_legend_diagonal_sweep(
            &clipped,
            inner_clip_rect,
            scale,
            [184, 96, 255],
            [244, 214, 255],
            t + phase_seed * 2.45,
            2.45,
            0.30,
            false,
            0.80,
        ),
        SlotAuraTier::Treasure => paint_legend_diagonal_sweep(
            &clipped,
            inner_clip_rect,
            scale,
            [72, 180, 255],
            [216, 244, 255],
            t + phase_seed * 3.4,
            3.40,
            0.26,
            false,
            0.52,
        ),
        SlotAuraTier::None => None,
    };

    // 2. Forged Double-Bevel Metallic Border + Gilded Corner Brackets (`鎏金边框与包角`)
    let (rim_outer, rim_hi, corner_len) = match tier {
        SlotAuraTier::Divine => ([236, 152, 22], [255, 236, 134], 6.5),
        SlotAuraTier::MythicPet => (
            prismatic_rgb(t * 0.52 + phase_seed),
            [255, 246, 200],
            6.5,
        ),
        SlotAuraTier::Immortal => ([178, 88, 255], [242, 208, 255], 5.5),
        SlotAuraTier::Treasure => ([74, 174, 255], [198, 238, 255], 4.5),
        SlotAuraTier::None => return,
    };
    // Subtle tight breathing border halo (never spills past 1.5px!)
    if tier >= SlotAuraTier::Immortal {
        painter.rect_stroke(
            border_rect.expand(0.65 * scale),
            CornerRadius::same((r + 1.0).round().clamp(0.0, 255.0) as u8),
            Stroke::new(2.4 * scale, rgba(rim_outer, 0.34 * pulse)),
            StrokeKind::Inside,
        );
    }
    painter.rect_stroke(
        border_rect,
        cr,
        Stroke::new((if tier >= SlotAuraTier::Divine { 1.65 } else { 1.2 }) * scale, rgba(rim_outer, 0.92 * pulse)),
        StrokeKind::Inside,
    );
    if tier >= SlotAuraTier::Divine {
        painter.rect_stroke(
            border_rect.shrink(0.8 * scale),
            cr,
            Stroke::new(0.75 * scale, rgba(rim_hi, 0.65 * pulse)),
            StrokeKind::Inside,
        );
    }
    paint_gilded_corners(
        &painter,
        border_rect,
        scale,
        rim_outer,
        rim_hi,
        if tier >= SlotAuraTier::Divine { 0.95 } else { 0.72 * pulse },
        corner_len,
    );

    if tier == SlotAuraTier::Treasure {
        return;
    }

    // 3. Iconic Web-Legend Flowing Liquid-Gold Perimeter Beams (`双轨游龙跑马流光`)
    let (stream_count, speed, tail_frac) = match tier {
        SlotAuraTier::Divine => (2usize, 0.52_f32, 0.44_f32),
        SlotAuraTier::MythicPet => (2usize, 0.58_f32, 0.46_f32),
        SlotAuraTier::Immortal => (2usize, 0.42_f32, 0.34_f32),
        _ => (0, 0.0, 0.0),
    };
    paint_perimeter_streams(&painter, border_rect, r, scale, tier, flags, t, phase_seed, stream_count, speed, tail_frac);

    // 4. Alternating 4-Corner Razor 8-Ray Diamond Needle Flares (`四角星芒一闪`)
    paint_corner_flares(&painter, border_rect, scale, tier, flags, t, phase_seed, sweep_prog);

    // 5. Crisp Clipped Rising Molten-Gold Embers inside the frame
    if tier >= SlotAuraTier::Divine {
        let spark_n: u32 = if tier == SlotAuraTier::MythicPet || flags.god_roll { 5 } else { 4 };
        for i in 0..spark_n {
            let p = (t * (0.68 + i as f32 * 0.14) + phase_seed * 1.7 + i as f32 * 0.23).fract();
            let sx = inner_clip_rect.left()
                + (0.12 + ((i as f32 * 0.27 + phase_seed * 0.61).fract()) * 0.76) * inner_clip_rect.width();
            let sy = inner_clip_rect.bottom() - (0.08 + p * 0.86) * inner_clip_rect.height();
            let a = (p * 4.5).min(1.0) * (1.0 - p).powf(1.25) * 0.92;
            let sp_rgb = if tier == SlotAuraTier::MythicPet {
                prismatic_rgb(t * 0.75 + i as f32 * 0.25)
            } else {
                [255, 224, 96]
            };
            let sr = (1.1 + (1.0 - p) * 1.15) * scale;
            clipped.circle_filled(Pos2::new(sx, sy), sr * 1.65, rgba([255, 146, 16], a * 0.38));
            clipped.circle_filled(Pos2::new(sx, sy), sr * 0.75, rgba(sp_rgb, a));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_perimeter_streams(
    painter: &Painter,
    border_rect: Rect,
    r: f32,
    scale: f32,
    tier: SlotAuraTier,
    flags: SlotAuraFlags,
    t: f32,
    phase_seed: f32,
    stream_count: usize,
    speed: f32,
    tail_frac: f32,
) {
    const SEGMENTS: usize = 28;
    for c_idx in 0..stream_count {
        let offset = c_idx as f32 / stream_count as f32;
        let head_u = (t * speed + phase_seed + offset).rem_euclid(1.0);
        let (bloom_rgb, mid_rgb, hot_rgb) = stream_palette(tier, c_idx, t, phase_seed);

        let mut prev = perimeter_point(border_rect, r, head_u);
        for step in 1..=SEGMENTS {
            let frac = step as f32 / SEGMENTS as f32;
            let u = (head_u - frac * tail_frac).rem_euclid(1.0);
            let cur = perimeter_point(border_rect, r, u);
            let falloff = (1.0 - frac).powf(1.32);

            // Pass 1: Warm fiery outer bloom hugging the golden border
            painter.line_segment(
                [prev, cur],
                Stroke::new((4.8 * falloff + 0.7) * scale, rgba(bloom_rgb, 0.36 * falloff)),
            );
            // Pass 2: Rich saturated 24K liquid-gold body
            painter.line_segment(
                [prev, cur],
                Stroke::new((2.65 * falloff + 0.45) * scale, rgba(mid_rgb, 0.90 * falloff)),
            );
            // Pass 3: Bright champagne-gold specular ridge
            painter.line_segment(
                [prev, cur],
                Stroke::new((1.4 * falloff + 0.25) * scale, rgba(hot_rgb, 0.96 * falloff)),
            );
            // Pass 4: Pure incandescent white plasma core on leading 38% of beam
            if frac < 0.38 {
                let w_f = 1.0 - frac / 0.38;
                painter.line_segment(
                    [prev, cur],
                    Stroke::new((0.95 * w_f + 0.2) * scale, rgba([255, 255, 252], 0.98 * w_f)),
                );
            }
            prev = cur;
        }

        // Blazing leading comet head with razor 8-ray needle flare!
        let head_pos = perimeter_point(border_rect, r, head_u);
        let flare_r = (if tier >= SlotAuraTier::Divine { 6.8 } else { 4.8 })
            * (if flags.god_roll { 1.18 } else { 1.0 })
            * scale;
        paint_needle_flare(painter, head_pos, flare_r, scale, bloom_rgb, hot_rgb, 0.98, 0.54);
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_corner_flares(
    painter: &Painter,
    rect: Rect,
    scale: f32,
    tier: SlotAuraTier,
    flags: SlotAuraFlags,
    t: f32,
    phase_seed: f32,
    sweep_prog: Option<f32>,
) {
    let corners = [
        rect.right_top(),
        rect.left_bottom(),
        rect.left_top(),
        rect.right_bottom(),
    ];
    let (halo_rgb, spike_rgb) = match tier {
        SlotAuraTier::Divine => ([255, 168, 24], [255, 252, 212]),
        SlotAuraTier::MythicPet => (prismatic_rgb(t * 0.65 + phase_seed), [255, 254, 240]),
        SlotAuraTier::Immortal => ([188, 96, 255], [248, 224, 255]),
        _ => return,
    };
    let count = if tier >= SlotAuraTier::Divine { 4 } else { 2 };
    for (idx, &pos) in corners.iter().take(count).enumerate() {
        let wave = ((t * 2.25 + phase_seed * TAU + idx as f32 * 1.57).sin()).max(0.0).powf(2.2);
        // Extra crisp glint burst when the 45° diagonal sweep passes top-left (idx=2) or bottom-right (idx=3)
        let sweep_boost = match (idx, sweep_prog) {
            (2, Some(p)) if p < 0.35 => (1.0 - p / 0.35) * 0.9,
            (3, Some(p)) if p > 0.65 => ((p - 0.65) / 0.35) * 0.9,
            _ => 0.0,
        };
        let strength = (wave * 0.85 + sweep_boost).min(1.0);
        if strength > 0.14 {
            let base_r = if tier >= SlotAuraTier::Divine { 6.2 } else { 4.4 };
            let r_px = (base_r * (0.45 + 0.65 * strength)) * scale;
            paint_needle_flare(painter, pos, r_px, scale, halo_rgb, spike_rgb, strength * 0.96, 0.48);
        }
    }
    // Crisp cyan-ice enchantment sparkle right beside the bottom-right `附` badge
    if flags.enchanted {
        let e_pulse = 0.55 + 0.45 * (t * 4.4 + phase_seed * TAU).sin().abs();
        let e_pos = Pos2::new(rect.right() - 2.0 * scale, rect.bottom() - 2.0 * scale);
        paint_needle_flare(painter, e_pos, 4.6 * scale * e_pulse, scale, [48, 216, 255], [220, 252, 255], 0.92 * e_pulse, 0.42);
    }
}

/// Returns `(outer_bloom_rgb, mid_plasma_rgb, hot_core_rgb)`.
fn stream_palette(tier: SlotAuraTier, c_idx: usize, t: f32, phase_seed: f32) -> ([u8; 3], [u8; 3], [u8; 3]) {
    match tier {
        // Pure iconic Web-Legend molten imperial gold on BOTH streams!
        SlotAuraTier::Divine => {
            if c_idx == 0 {
                ([255, 112, 0], [255, 206, 36], [255, 248, 186])
            } else {
                ([255, 138, 12], [255, 222, 62], [255, 252, 210])
            }
        }
        SlotAuraTier::MythicPet => {
            let p = prismatic_rgb(t * 0.55 + phase_seed + c_idx as f32 * 0.45);
            let hot = [p[0].saturating_add(75), p[1].saturating_add(75), p[2].saturating_add(75)];
            (p, hot, [255, 252, 236])
        }
        SlotAuraTier::Immortal => ([146, 52, 255], [208, 124, 255], [250, 228, 255]),
        _ => ([72, 174, 255], [156, 224, 255], [234, 250, 255]),
    }
}

/// Smooth imperial-gold ↔ crimson-rose ↔ celestial-violet ↔ spirit-cyan mythic palette.
fn prismatic_rgb(u: f32) -> [u8; 3] {
    let stops: [[f32; 3]; 4] = [
        [255.0, 204.0, 48.0],  // imperial 24K gold
        [255.0, 96.0, 176.0],  // lotus rose-magenta
        [164.0, 108.0, 255.0], // celestial violet
        [68.0, 232.0, 255.0],  // azure spirit cyan
    ];
    let p = u.rem_euclid(1.0) * stops.len() as f32;
    let idx = (p.floor() as usize) % stops.len();
    let next = (idx + 1) % stops.len();
    let f = p - p.floor();
    let mix = |k: usize| (stops[idx][k] + (stops[next][k] - stops[idx][k]) * f).round() as u8;
    [mix(0), mix(1), mix(2)]
}
