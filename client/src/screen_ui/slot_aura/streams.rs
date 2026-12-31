//! Perimeter comet streams, corner needle flares, and tier palettes for slot auras.

use bevy_egui::egui::{Painter, Pos2, Rect, Stroke};

use super::geometry::{paint_needle_flare, perimeter_point, rgba};
use super::{SlotAuraFlags, SlotAuraTier};

/// Rounds of the running light in a second.
const STREAM_SPEED: f32 = 0.52;
const STREAMS: usize = 2;
/// How much of the border the tail of a light covers.
const STREAM_TAIL: f32 = 0.44;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_perimeter_streams(
    painter: &Painter,
    border_rect: Rect,
    r: f32,
    scale: f32,
    tier: SlotAuraTier,
    flags: SlotAuraFlags,
    t: f32,
) {
    const SEGMENTS: usize = 28;
    for c_idx in 0..STREAMS {
        let offset = c_idx as f32 / STREAMS as f32;
        let head_u = (t * STREAM_SPEED + offset).rem_euclid(1.0);
        let (bloom_rgb, mid_rgb, hot_rgb) = stream_palette(tier, c_idx, t);

        let mut prev = perimeter_point(border_rect, r, head_u);
        for step in 1..=SEGMENTS {
            let frac = step as f32 / SEGMENTS as f32;
            let u = (head_u - frac * STREAM_TAIL).rem_euclid(1.0);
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
pub(super) fn paint_corner_flares(
    painter: &Painter,
    rect: Rect,
    scale: f32,
    tier: SlotAuraTier,
    flags: SlotAuraFlags,
    t: f32,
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
        SlotAuraTier::MythicPet => (prismatic_rgb(t * 0.65), [255, 254, 240]),
        SlotAuraTier::Immortal => ([188, 96, 255], [248, 224, 255]),
        _ => return,
    };
    let count = if tier >= SlotAuraTier::Divine { 4 } else { 2 };
    for (idx, &pos) in corners.iter().take(count).enumerate() {
        let wave = ((t * 2.25 + idx as f32 * 1.57).sin()).max(0.0).powf(2.2);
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
        let e_pulse = 0.55 + 0.45 * (t * 4.4).sin().abs();
        let e_pos = Pos2::new(rect.right() - 2.0 * scale, rect.bottom() - 2.0 * scale);
        paint_needle_flare(
            painter,
            e_pos,
            4.6 * scale * e_pulse,
            scale,
            [48, 216, 255],
            [220, 252, 255],
            0.92 * e_pulse,
            0.42,
        );
    }
}

/// Returns `(outer_bloom_rgb, mid_plasma_rgb, hot_core_rgb)`.
fn stream_palette(tier: SlotAuraTier, c_idx: usize, t: f32) -> ([u8; 3], [u8; 3], [u8; 3]) {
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
            let p = prismatic_rgb(t * 0.55 + c_idx as f32 * 0.45);
            let hot = [p[0].saturating_add(75), p[1].saturating_add(75), p[2].saturating_add(75)];
            (p, hot, [255, 252, 236])
        }
        SlotAuraTier::Immortal => ([146, 52, 255], [208, 124, 255], [250, 228, 255]),
        _ => ([72, 174, 255], [156, 224, 255], [234, 250, 255]),
    }
}

/// Smooth imperial-gold ↔ crimson-rose ↔ celestial-violet ↔ spirit-cyan mythic palette.
pub(super) fn prismatic_rgb(u: f32) -> [u8; 3] {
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
