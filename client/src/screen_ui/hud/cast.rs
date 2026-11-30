use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use super::{assets, HudFrame};

pub fn draw(
    ui: &egui::Ui,
    frame: &mut HudFrame<'_>,
    preparation: &crate::preparation_lifecycle::CastPreparation,
    now: f64,
) {
    let Some(active) = &preparation.active else {
        return;
    };
    let elapsed = ((now * 1_000.0).round() as u64).saturating_sub(active.started_at_ms);
    let fraction = if active.duration_ms == 0 {
        1.0
    } else {
        (elapsed as f32 / active.duration_ms as f32).clamp(0.0, 1.0)
    };
    let outer = frame.rect(325.0, 515.0, 149.0, 21.0);
    let frame_uri = assets::frame_uri("skill-progress-frame", 0);
    let frame_state = assets::paint(ui, frame_uri.clone(), outer);
    frame.record(
        "hud.cast",
        "hud",
        UiNodeKind::Image,
        (325.0, 515.0, 149.0, 21.0),
        vec![UiPaintTrace::Image {
            asset_id: "skill-progress-frame".into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.observe_image("hud.cast", frame_uri, frame_state);
    let progress_uri = assets::frame_uri("skill-progress", 0);
    let progress_state = assets::paint_cropped(
        ui,
        progress_uri.clone(),
        frame.rect(332.0, 520.0, 135.0, 11.0),
        fraction,
    );
    frame.record(
        "hud.cast.progress",
        "hud.cast",
        UiNodeKind::Image,
        (332.0, 520.0, 135.0 * fraction, 11.0),
        vec![UiPaintTrace::Image {
            asset_id: "skill-progress".into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.observe_image("hud.cast.progress", progress_uri.clone(), progress_state);
    frame.record(
        "hud.cast.progress.paint",
        "hud.cast.progress",
        UiNodeKind::Image,
        (332.0, 520.0, 135.0, 11.0),
        vec![UiPaintTrace::Image {
            asset_id: "skill-progress".into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.observe_image("hud.cast.progress.paint", progress_uri, progress_state);
    text(
        ui,
        frame,
        "hud.cast.name",
        "hud.cast",
        &active.skill_name,
        325.0,
        520.0,
        149.0,
        12.0,
        egui::Color32::from_rgb(255, 199, 99),
    );
}

#[allow(clippy::too_many_arguments)]
fn text(
    ui: &egui::Ui,
    frame: &mut HudFrame<'_>,
    id: &str,
    parent: &str,
    value: &str,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    color: egui::Color32,
) {
    let rect = frame.rect(x, y, width, height);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        value,
        crate::screen_ui::fonts::source(frame.plane.scale),
        color,
    );
    frame.record(
        id,
        parent,
        UiNodeKind::Text,
        (x, y, width, height),
        vec![UiPaintTrace::Text {
            value: value.into(),
            role: id.into(),
            font_size_centi: 1200,
            color: "ui.text".into(),
        }],
        None,
    );
}
