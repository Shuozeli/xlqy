//! 生活技能 window paint primitives: list frames, source text, images and
//! image buttons, each recorded into the semantic UI trace.
use bevy_egui::egui;
use xlqy_core::UiEvent;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use crate::screen_ui::{frame::ScreenFrame, source_text};

pub(super) fn list_box(ui: &egui::Ui, frame: &ScreenFrame<'_>, source: (f32, f32, f32, f32)) {
    ui.painter().rect_stroke(
        frame.rect(source.0, source.1, source.2, source.3),
        0.0,
        (1.0, egui::Color32::from_rgb(64, 111, 92)),
        egui::StrokeKind::Inside,
    );
}

pub(super) fn label(
    ui: &egui::Ui,
    frame: &ScreenFrame<'_>,
    rect: (f32, f32, f32, f32),
    value: &str,
    color: egui::Color32,
) {
    let value = source_text::ellipsize(value, rect.2);
    source_text::paint(
        ui,
        frame.plane,
        frame.rect(rect.0, rect.1, rect.2, rect.3).min,
        &[(value.as_str(), color)],
    );
}

pub(super) fn centered(
    ui: &egui::Ui,
    frame: &ScreenFrame<'_>,
    rect: (f32, f32, f32, f32),
    value: &str,
    color: egui::Color32,
) {
    let width = source_text::width(value);
    let x = rect.0 + ((rect.2 - width) * 0.5).max(0.0);
    label(
        ui,
        frame,
        (x, rect.1 + 4.0, width.min(rect.2), 12.0),
        value,
        color,
    );
}

pub(super) fn paint(ui: &egui::Ui, uri: &str, rect: egui::Rect) {
    egui::Image::from_uri(uri)
        .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
        .fit_to_exact_size(rect.size())
        .paint_at(ui, rect);
}

fn texture_state(context: &egui::Context, uri: &str) -> &'static str {
    match context.try_load_texture(
        uri,
        crate::screen_ui::root::sampling::ui_texture_options(),
        egui::load::SizeHint::default(),
    ) {
        Ok(egui::load::TexturePoll::Ready { .. }) => "Loaded",
        Ok(egui::load::TexturePoll::Pending { .. }) => "Loading",
        Err(_) => "Failed",
    }
}

pub(super) fn image(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: Option<&str>,
    id: &str,
    asset: &str,
    rect: (f32, f32, f32, f32),
) {
    let observation = uri.map(|uri| {
        paint(ui, uri, frame.rect(rect.0, rect.1, rect.2, rect.3));
        (uri.to_owned(), texture_state(ui.ctx(), uri))
    });
    frame.record(
        id,
        "window.LifeSkill",
        UiNodeKind::Image,
        rect,
        vec![UiPaintTrace::Image {
            asset_id: asset.into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    if let Some((uri, state)) = observation {
        frame.observe_image(id, uri, state);
    }
}

pub(super) fn image_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: Option<&str>,
    id: &str,
    asset: &str,
    rect: (f32, f32, f32, f32),
    event: UiEvent,
) -> bool {
    let response = frame.interact(ui, id, frame.rect(rect.0, rect.1, rect.2, rect.3));
    let observation = uri.map(|uri| {
        paint(ui, uri, frame.rect(rect.0, rect.1, rect.2, rect.3));
        (uri.to_owned(), texture_state(ui.ctx(), uri))
    });
    if response.clicked() {
        frame.events.push(event);
    }
    frame.record(
        id,
        "window.LifeSkill",
        UiNodeKind::Button,
        rect,
        vec![UiPaintTrace::Image {
            asset_id: asset.into(),
            mode: UiImageMode::Exact,
        }],
        Some("typed_ui_event"),
    );
    if let Some((uri, state)) = observation {
        frame.observe_image(id, uri, state);
    }
    response.clicked()
}
