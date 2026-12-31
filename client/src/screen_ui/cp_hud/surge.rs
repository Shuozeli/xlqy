//! 《魔域》-Style 4-Stage Main-Screen Combat Power Surge Celebration (`cp_hud::surge`).
//!
//! Observes authoritative `V3LiveState.combat_power.total_cp` every frame:
//! - Sets silent baseline on first sync (zero false popup at login).
//! - Coalesces rapid multi-slot gear swaps within `0.55s` into one smooth roll.
//! - On CP gain (`delta > 0`): fires click-through 2.75s center-top celebration:
//!     1. `0.00..0.24s` Underdamped spring slam (`2.15× → 1.0×`) + sword-flash + shockwave ring
//!     2. `0.16..1.34s` `EaseOutQuart` rolling 3D gold art-numerals + emerald `▲ +增量` + embers
//!     3. `1.32..2.05s` Final lock-in micro-punch (`1.14× → 1.0×`) + milestone breakthrough tag
//!     4. `2.15..2.75s` Smooth lift & fade-out while top-left emblem pulses gold
//! - On CP drop (`delta < 0`): restrained dark-red sculpted `▼ -增量` next to the emblem (`1.15s`).

use std::f32::consts::TAU;

use bevy_egui::egui::{self, Align2, Pos2, Shape, Stroke, Vec2};
use xlqy_testkit::{UiNodeKind, UiPaintTrace, UiRenderTree};

use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::root::SourcePlane;
use crate::screen_ui::title_vfx::motif::{rgba, seed_f32};
use crate::screen_ui::title_vfx::ornaments::paint_ellipse_filled;

use super::art::{cp_atlas_texture, paint_art_string, paint_hero_title};
use super::change::{CpSurgeRuntime, Moment, DROP_DURATION, SURGE_DURATION};
use super::emblem::EMBLEM_SRC;
use super::glyphs::{format_commas, ArtInk};

/// Draw the click-through 《魔域》 Combat Power Surge celebration (or restrained drop).
pub fn draw_surge_banner(
    ctx: &egui::Context,
    plane: SourcePlane,
    runtime: &mut CpSurgeRuntime,
    now: f64,
    trace: &mut UiRenderTree,
) {
    let Some(act) = runtime.active.clone() else {
        return;
    };
    let is_up = act.delta > 0;
    let dur = if is_up { SURGE_DURATION } else { DROP_DURATION };
    let age = now - act.started_at;
    if age < 0.0 || age >= dur {
        runtime.active = None;
        return;
    }

    ctx.request_repaint();
    let s = plane.scale;
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("v3.hud.cp_surge.layer"));
    let painter = ctx.layer_painter(layer).with_clip_rect(plane.rect);
    let tex = cp_atlas_texture(ctx);

    if !is_up {
        // Restrained dark-red drop next to top-left CP emblem
        let a = (1.0 - (age / dur) as f32).clamp(0.0, 1.0);
        let pos = plane
            .rect(
                EMBLEM_SRC.0 + EMBLEM_SRC.2 + 8.0,
                EMBLEM_SRC.1 + 19.0 - (age as f32) * 16.0,
                0.0,
                0.0,
            )
            .min;
        let txt = format!("▼ -{}", format_commas(act.delta.unsigned_abs()));
        if let Some(t_handle) = tex.as_ref() {
            paint_art_string(&painter, t_handle, pos.x, pos.y, 16.0 * s, &txt, ArtInk::Crimson, false, a);
        } else {
            painter.text(
                pos,
                Align2::LEFT_CENTER,
                &txt,
                crate::screen_ui::fonts::modern(12.0 * s),
                rgba([255, 102, 102], a),
            );
        }
        return;
    }

    // === 4-STAGE 《魔域》 CELEBRATION CHOREOGRAPHY ===
    let age_f = age as f32;
    let Moment { shown_cp: cur_roll, scale: scale_k, alpha, lift } = act.moment(age);

    let c = plane.rect(400.0, 102.0 - lift, 0.0, 0.0).min;

    // 1. Expanding polar golden shockwave ring at impact (0..0.55s)
    if age_f < 0.55 {
        let su = age_f / 0.55;
        let rx = (34.0 + su * 210.0) * s;
        let ry = (14.0 + su * 54.0) * s;
        let pts: Vec<Pos2> = (0..=36)
            .map(|i| {
                let a = (i as f32 / 36.0) * TAU;
                Pos2::new(c.x + a.cos() * rx, c.y + a.sin() * ry)
            })
            .collect();
        painter.add(Shape::line(
            pts,
            Stroke::new(((1.0 - su) * 4.5 * s).max(0.8), rgba([255, 220, 102], (1.0 - su) * 0.85)),
        ));
    }

    // 2. Blazing tapered sword-slash ribbon backdrop behind the sculpted text
    let rib_w = (age_f / 0.16).min(1.0) * 430.0 * s;
    let rib_h = 54.0 * s;
    paint_ellipse_filled(&painter, c, rib_w * 0.54, rib_h * 0.72, rgba([255, 162, 34], 0.20 * alpha), 28);
    paint_ellipse_filled(&painter, c, rib_w * 0.46, rib_h * 0.56, rgba([56, 20, 6], 0.78 * alpha), 26);
    // Razor-sharp horizontal sword-light flare lines
    let flare_a = (if age_f < 0.35 { 0.92 } else { 0.48 }) * alpha;
    for dy in [-23.0 * s, 23.0 * s] {
        painter.line_segment(
            [Pos2::new(c.x - rib_w * 0.50, c.y + dy), Pos2::new(c.x + rib_w * 0.50, c.y + dy)],
            Stroke::new(1.5 * s, rgba([255, 238, 160], flare_a)),
        );
    }

    // 3. Sculpted 3D Art-Text Row: 「战斗力」 + Rolling Gold Numbers + Emerald 「▲ +增量」
    let num_str = format_commas(cur_roll);
    let delta_str = format!("▲ +{}", format_commas(act.delta.unsigned_abs()));
    if let Some(t_handle) = tex.as_ref() {
        let hdr_h = 34.0 * s * scale_k;
        let num_h = 30.0 * s * scale_k;
        let del_h = 22.0 * s * scale_k;
        paint_hero_title(&painter, t_handle, Pos2::new(c.x - 100.0 * s, c.y), hdr_h, false, alpha);
        paint_art_string(&painter, t_handle, c.x + 2.0 * s, c.y, num_h, &num_str, ArtInk::Gold, true, alpha);
        paint_art_string(&painter, t_handle, c.x + 116.0 * s, c.y, del_h, &delta_str, ArtInk::Emerald, true, alpha);
    } else {
        let fallback = xlqy_core::tr!("战斗力 {} {}", num_str, delta_str);
        painter.text(
            c,
            Align2::CENTER_CENTER,
            &fallback,
            crate::screen_ui::fonts::modern(18.0 * s * scale_k),
            rgba([255, 224, 102], alpha),
        );
    }

    // 4. Optional Realm / Map Milestone Breakthrough Sub-Banner
    if let Some(ms) = act.milestone_text.as_deref() {
        painter.text(
            Pos2::new(c.x, c.y + 32.0 * s),
            Align2::CENTER_CENTER,
            ms,
            crate::screen_ui::fonts::modern(10.0 * s),
            rgba([255, 232, 132], alpha),
        );
    }

    // 5. Rising curl-noise golden & emerald celebration embers
    for i in 0..22u32 {
        let life = (age_f + seed_f32(i * 17 + 3) * 0.55) % 1.25;
        let p_u = life / 1.25;
        let px = c.x + (seed_f32(i * 31 + 7) - 0.5) * 320.0 * s + (age_f * 6.0 + i as f32).sin() * 8.0 * s;
        let py = c.y + (16.0 - p_u * 68.0) * s;
        let pa = (1.0 - p_u) * alpha * 0.85;
        let col = if i % 4 == 0 { [92, 255, 158] } else { [255, 218, 96] };
        painter.circle_filled(Pos2::new(px, py), (1.3 + (1.0 - p_u) * 1.8) * s, rgba(col, pa));
    }

    // Record trace node so E2E & snapshot tests can observe the live surge celebration!
    let src_box = (185.0, 74.0, 430.0, 56.0);
    let _ = Vec2::ZERO;
    let (mut dummy_rects, mut dummy_events) = (Vec::new(), Vec::new());
    let mut sf = ScreenFrame::new(plane, &mut dummy_rects, &mut dummy_events, trace);
    sf.record(
        "v3.hud.cp_surge",
        "ui.screen-tree",
        UiNodeKind::Panel,
        src_box,
        vec![UiPaintTrace::Text {
            value: format!("{num_str} {delta_str}"),
            role: "v3.cp_surge.value".into(),
            font_size_centi: 2600,
            color: "#ffd95e".into(),
        }],
        None,
    );
}
