//! 过关特效 on the desktop (`docs/stage-clear-fireworks.md`): the shared
//! `xlqy_core::fireworks` show painted over the game world and the screen
//! fade, under the HUD, windows and dialogs.
//!
//! It paints on its own egui layer through a layer painter: no Area, no
//! widget and no interactive rect, so it never takes a click from the world
//! or the UI. Per spark: an additive halo, an additive streak and a bright
//! core (whiter while fresh); a short additive glow where a rocket bursts;
//! then the server's title in gold on a dark translucent ribbon.

#[cfg(test)]
mod tests;

use bevy::prelude::{Res, ResMut};
use bevy_egui::egui::{self, Color32, Stroke};
use xlqy_core::fireworks::{scene, FireworksPlayer, Scene, Spark, HEIGHT, WIDTH};
use xlqy_core::stage_clear::StageCleared;
use xlqy_testkit::{UiNodeKind, UiPaintTrace, UiRenderTree};

use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};

/// Above the world and the screen fade (`Background`), below the HUD,
/// windows, dialogs and tooltips (`Foreground` and up).
pub(crate) const LAYER_ORDER: egui::Order = egui::Order::Middle;
pub(crate) const ID: &str = "hud.fireworks";
pub(crate) const BANNER_ID: &str = "hud.fireworks.banner";
/// Banner centre height (source px): upper middle, clear of the player.
const BANNER_Y: f32 = 200.0;
/// Halo radius as a multiple of the core radius.
const HALO: f32 = 2.8;
const GOLD: Color32 = Color32::from_rgb(255, 214, 102);
const SHADOW: Color32 = Color32::from_rgb(48, 22, 4);
const RIBBON: Color32 = Color32::from_rgba_premultiplied(12, 8, 5, 190);

/// Banner font size, height and narrowest width (source px).
struct BannerStyle {
    font: f32,
    height: f32,
    min_width: f32,
}

const STAGE_BANNER: BannerStyle = BannerStyle { font: 22.0, height: 42.0, min_width: 300.0 };
const FINALE_BANNER: BannerStyle = BannerStyle { font: 30.0, height: 56.0, min_width: 380.0 };

/// One screen frame: hand the queued stage clears to `player` on the HUD
/// clock (`now`, seconds), then paint its show, if one is playing.
pub(crate) fn play(
    context: &egui::Context,
    plane: SourcePlane,
    player: &mut FireworksPlayer,
    now: f64,
    trace: &mut UiRenderTree,
) {
    player.receive(crate::runtime::inbox::stage_clear::drain(), now);
    if let Some(show) = player.show(now) {
        paint(context, plane, show.cleared, &scene(show.cleared, show.elapsed), trace);
    }
}

/// While the window is minimised and no HUD is drawn: shows start on time and
/// are over when the window is back, instead of all starting then.
pub(crate) fn keep_time(
    mut runtime: ResMut<crate::screen_ui::root::ScreenUiRuntime>,
    timeline: Res<crate::clock::RenderTimeline>,
) {
    let queued = crate::runtime::inbox::stage_clear::drain();
    if !queued.is_empty() {
        runtime.fireworks.receive(queued, timeline.now_seconds());
    }
}

/// Paint one frame of the show for `cleared` and record it in the trace.
pub(crate) fn paint(
    context: &egui::Context,
    plane: SourcePlane,
    cleared: &StageCleared,
    scene: &Scene,
    trace: &mut UiRenderTree,
) {
    let plane = plane.base();
    let layer = egui::LayerId::new(LAYER_ORDER, egui::Id::new(ID));
    let painter = context.layer_painter(layer).with_clip_rect(plane.rect);
    let s = plane.scale;
    let at = |(x, y): (f32, f32)| plane.rect(x, y, 0.0, 0.0).min;
    for flash in &scene.flashes {
        painter.circle_filled(at(flash.at), flash.radius * s, glow(flash.rgb, flash.alpha));
    }
    for spark in &scene.sparks {
        paint_spark(&painter, spark, at(spark.at), at(spark.tail), spark.radius * s);
    }
    let banner = (scene.banner > 0.0).then(|| paint_banner(&painter, plane, cleared, scene.banner));
    record(trace, plane, cleared, banner);
}

fn paint_spark(painter: &egui::Painter, spark: &Spark, head: egui::Pos2, tail: egui::Pos2, radius: f32) {
    if spark.glow > 0.0 {
        painter.circle_filled(head, radius * HALO, glow(spark.rgb, 0.3 * spark.glow));
    }
    if tail != head {
        painter.line_segment([tail, head], Stroke::new(radius * 1.2, glow(spark.rgb, 0.75 * spark.alpha)));
    }
    painter.circle_filled(head, radius, core(spark.rgb, spark.heat, spark.alpha));
}

/// An additive colour: it brightens what is under it, never darkens it.
fn glow(rgb: [u8; 3], strength: f32) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
        .gamma_multiply(strength.clamp(0.0, 1.0))
        .additive()
}

/// A spark's core: its colour pulled towards white (fully while white-hot).
fn core(rgb: [u8; 3], heat: f32, alpha: f32) -> Color32 {
    let white = 0.45 + 0.55 * heat.clamp(0.0, 1.0);
    let channel = |value: u8| (f32::from(value) + (255.0 - f32::from(value)) * white).round() as u8;
    let opacity = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(channel(rgb[0]), channel(rgb[1]), channel(rgb[2]), opacity)
}

fn banner_style(cleared: &StageCleared) -> &'static BannerStyle {
    if cleared.finished {
        &FINALE_BANNER
    } else {
        &STAGE_BANNER
    }
}

/// The centred title ribbon at `alpha`; returns its source rect.
fn paint_banner(
    painter: &egui::Painter,
    plane: SourcePlane,
    cleared: &StageCleared,
    alpha: f32,
) -> (f32, f32, f32, f32) {
    let (style, s) = (banner_style(cleared), plane.scale);
    let font = crate::screen_ui::fonts::modern(style.font * s);
    let galley = painter.layout_no_wrap(cleared.title.clone(), font, GOLD);
    let width = (galley.size().x / s + 72.0).clamp(style.min_width, WIDTH - 20.0);
    let source = ((WIDTH - width) / 2.0, BANNER_Y - style.height / 2.0, width, style.height);
    let rect = plane.rect(source.0, source.1, source.2, source.3);
    if cleared.finished {
        painter.rect_filled(rect.expand(6.0 * s), 12.0 * s, glow([255, 196, 80], 0.14 * alpha));
    }
    painter.rect_filled(rect, 6.0 * s, RIBBON.gamma_multiply(alpha));
    let rule = Stroke::new(1.0 * s, GOLD.gamma_multiply(0.75 * alpha));
    for y in [rect.top() + 3.0 * s, rect.bottom() - 3.0 * s] {
        painter.line_segment([egui::pos2(rect.left() + 10.0 * s, y), egui::pos2(rect.right() - 10.0 * s, y)], rule);
    }
    let text = rect.center() - galley.size() / 2.0;
    let shadow = text + egui::vec2(1.5 * s, 1.5 * s);
    painter.galley_with_override_text_color(shadow, galley.clone(), SHADOW.gamma_multiply(alpha));
    painter.galley_with_override_text_color(text, galley, GOLD.gamma_multiply(alpha));
    source
}

/// Trace the show (a click-through, full-screen effect) and its banner.
fn record(trace: &mut UiRenderTree, plane: SourcePlane, cleared: &StageCleared, banner: Option<(f32, f32, f32, f32)>) {
    // Nothing here is interactive: the frame's rects and events stay local.
    let (mut rects, mut events) = (Vec::new(), Vec::new());
    let mut frame = ScreenFrame::new(plane, &mut rects, &mut events, trace);
    frame.record(ID, "ui.screen-tree", UiNodeKind::Container, (0.0, 0.0, WIDTH, HEIGHT), Vec::new(), None);
    if let Some(source) = banner {
        let paint = vec![UiPaintTrace::Text {
            value: cleared.title.clone(),
            role: BANNER_ID.into(),
            font_size_centi: (banner_style(cleared).font * 100.0) as i32,
            color: "ui.gold".into(),
        }];
        frame.record(BANNER_ID, ID, UiNodeKind::Text, source, paint, None);
    }
}
