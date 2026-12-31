//! Live World-Space Overhead Title VFX layer (`egui::Order::Middle`,
//! click-through), foreshortened Tier 3/4 ground spirit-array rings, and
//! equip/switch fanfare burst shockwaves.

use bevy_egui::egui::{self, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use xlqy_testkit::{UiNodeKind, UiPaintTrace, UiRenderTree};

pub use crate::overhead_titles::effects::{TitleBurst, TitleVfxRuntime};
use crate::overhead_titles::effects::{self, actor_seed};
use crate::overhead_titles::{title_atlas_cell_uv, OverheadTitleAnchor};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::root::SourcePlane;

use super::crest::paint_title_crest;
use super::motif::{classify_motif, color32, TitleMotif};
use super::ornaments::positions;

/// Above the Bevy 2D world (`Background`), cleanly beneath HUD, windows,
/// dialogs, and tooltips (`Foreground`+).
pub const LAYER_ORDER: egui::Order = egui::Order::Middle;
pub const LAYER_ID: &str = "hud.world_titles";

/// Paint all live world overhead titles, Tier 3/4 ground spirit formations,
/// and any active local equip fanfare burst onto the click-through Middle layer.
#[allow(dead_code)]
pub fn draw_world_titles(
    ctx: &egui::Context,
    plane: SourcePlane,
    anchors: &[OverheadTitleAnchor],
    runtime: &mut TitleVfxRuntime,
    now: f64,
    trace: &mut UiRenderTree,
) {
    draw_world_titles_with_mode(ctx, plane, anchors, runtime, now, false, trace);
}

/// Mode-aware variant: when `gpu_shader_active` is `true`, baked titles are
/// rendered by the Bevy 0.19 WGSL `Material2d` world shader (`title_shader`),
/// while this layer still paints Tier 3/4 ground spirit formations, equip
/// fanfare bursts, hot-reloaded unknown-title fallback, and `UiRenderTree` traces.
pub fn draw_world_titles_with_mode(
    ctx: &egui::Context,
    plane: SourcePlane,
    anchors: &[OverheadTitleAnchor],
    runtime: &mut TitleVfxRuntime,
    now: f64,
    gpu_shader_active: bool,
    trace: &mut UiRenderTree,
) {
    if anchors.is_empty() && !runtime.has_active_burst(now) {
        return;
    }
    let base = plane.base();
    let s = base.scale;
    let layer = egui::LayerId::new(LAYER_ORDER, egui::Id::new(LAYER_ID));
    let painter = ctx.layer_painter(layer).with_clip_rect(base.rect);

    // Keep animating smoothly at 60fps whenever any animated title or burst is visible.
    if anchors.iter().any(|a| a.tier >= 1) || runtime.has_active_burst(now) {
        ctx.request_repaint();
    }

    for anchor in anchors {
        let head = base
            .rect(anchor.head_logical[0], anchor.head_logical[1], 0.0, 0.0)
            .min;
        let foot = base
            .rect(anchor.foot_logical[0], anchor.foot_logical[1], 0.0, 0.0)
            .min;
        let motif = classify_motif(&anchor.title, anchor.tier);
        let seed = actor_seed(&anchor.actor_id);

        // 1. Foreshortened Ground Spirit Formation Aura for Tier 3/4 titles
        if !anchor.on_sale {
            paint_ground_aura(&painter, foot, s, anchor.tier, motif, now as f32, seed);
        }

        // 2. Overhead Title Crest: handled by GPU WGSL Material2d when active & baked;
        //    otherwise drawn via our crisp calligraphy art-atlas / fallback painter.
        let handled_by_gpu =
            gpu_shader_active && title_atlas_cell_uv(&anchor.title).is_some();
        let plaque = if handled_by_gpu {
            let w = match anchor.tier {
                0 => 108.0,
                1 => 116.0,
                2 => 124.0,
                3 => 134.0,
                _ => 144.0,
            } * s;
            Rect::from_center_size(head, Vec2::new(w, w * 0.24))
        } else {
            paint_title_crest(
                &painter,
                head,
                s,
                &anchor.title,
                anchor.tier,
                Some(motif),
                now,
                seed,
            )
        };

        // 3. Equip/Switch Fanfare Burst right above local player's head
        if anchor.is_local {
            if let Some(burst) = runtime.world_burst.as_ref() {
                if let Some(elapsed) = burst.elapsed(now) {
                    paint_burst(&painter, head, s * 1.15, burst, elapsed);
                }
            }
        }

        record_world_title_trace(trace, base, anchor, plaque);
    }

    // Expire completed world burst cleanly
    if runtime
        .world_burst
        .as_ref()
        .is_some_and(|b| now - b.started_at >= TitleBurst::DURATION)
    {
        runtime.world_burst = None;
    }
}

/// Paint shapes of the shared effects.
fn paint_shapes(painter: &Painter, shapes: Vec<effects::Shape>) {
    painter.extend(shapes.into_iter().map(|shape| match shape {
        effects::Shape::Fill { points, color, edge } => {
            let edge = edge.map_or(Stroke::NONE, |(width, color)| Stroke::new(width, color32(color)));
            Shape::convex_polygon(positions(points), color32(color), edge)
        }
        effects::Shape::Line { points, width, color } => {
            Shape::line(positions(points), Stroke::new(width, color32(color)))
        }
    }));
}

/// 脚底光环 under the holder of a title of tier 3 or 4.
pub fn paint_ground_aura(
    painter: &Painter,
    foot: Pos2,
    scale: f32,
    tier: u8,
    motif: TitleMotif,
    t: f32,
    seed: u32,
) {
    paint_shapes(painter, effects::ground_aura(foot.into(), scale, tier, motif, t, seed));
}

/// The burst after a title was put on.
pub fn paint_burst(painter: &Painter, center: Pos2, scale: f32, burst: &TitleBurst, elapsed: f32) {
    paint_shapes(painter, burst.shapes(center.into(), scale, elapsed));
}

fn record_world_title_trace(
    trace: &mut UiRenderTree,
    base: SourcePlane,
    anchor: &OverheadTitleAnchor,
    plaque: Rect,
) {
    let x = (plaque.min.x - base.origin.x) / base.scale;
    let y = (plaque.min.y - base.origin.y) / base.scale;
    let w = plaque.width() / base.scale;
    let h = plaque.height() / base.scale;
    let (mut rects, mut events) = (Vec::new(), Vec::new());
    let mut frame = ScreenFrame::new(base, &mut rects, &mut events, trace);
    let paint = vec![UiPaintTrace::Text {
        value: anchor.title.clone(),
        role: format!("title.tier.{}", anchor.tier),
        font_size_centi: 1200,
        color: "#ffd458".to_string(),
    }];
    frame.record(
        &format!("actor.{}.title_vfx", anchor.actor_id),
        LAYER_ID,
        UiNodeKind::Text,
        (x, y, w, h),
        paint,
        None,
    );
}
