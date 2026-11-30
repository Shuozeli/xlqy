//! 任务 / 任务查询 window paint primitives: frames, images, the close and
//! action buttons and source text, each recorded into the UI trace.
use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, source_text};
use crate::ui::{UiEvent, WindowId};

use super::view::TEXT;

pub(super) fn window(frame: &mut ScreenFrame<'_>, id: &str, rect: (f32, f32, f32, f32)) {
    frame.record(
        id,
        "ui.screen-tree",
        UiNodeKind::Window,
        rect,
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame
        .interactive_rects
        .push(frame.rect(rect.0, rect.1, rect.2, rect.3));
}
pub(super) fn image(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: Option<&str>,
    id: &str,
    parent: &str,
    asset: &str,
    rect: (f32, f32, f32, f32),
) {
    if let Some(uri) = uri {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(frame.rect(rect.0, rect.1, rect.2, rect.3).size())
            .paint_at(ui, frame.rect(rect.0, rect.1, rect.2, rect.3));
    }
    frame.record(
        id,
        parent,
        UiNodeKind::Image,
        rect,
        vec![UiPaintTrace::Image {
            asset_id: asset.into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
}
pub(super) fn close(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    parent: &str,
    rect: (f32, f32, f32, f32),
    window: WindowId,
) {
    let response = frame.interact(
        ui,
        &format!("{parent}.close"),
        frame.rect(rect.0, rect.1, rect.2, rect.3),
    );
    if let Some(uri) = assets.image("close_button") {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(frame.rect(rect.0, rect.1, rect.2, rect.3).size())
            .paint_at(ui, frame.rect(rect.0, rect.1, rect.2, rect.3));
    }
    if response.clicked() {
        frame.events.push(UiEvent::CloseWindow(window));
    }
    frame.record(
        format!("{parent}.close"),
        parent,
        UiNodeKind::Button,
        rect,
        Vec::new(),
        Some("typed_ui_event"),
    );
}
pub(super) fn action(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: Option<&str>,
    id: &str,
    parent: &str,
    rect: (f32, f32, f32, f32),
    label: &str,
    event: Option<UiEvent>,
) {
    let interaction = event.is_some().then_some("typed_ui_event");
    let response = frame.interact(ui, id, frame.rect(rect.0, rect.1, rect.2, rect.3));
    if let Some(uri) = uri {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(frame.rect(rect.0, rect.1, rect.2, rect.3).size())
            .paint_at(ui, frame.rect(rect.0, rect.1, rect.2, rect.3));
    }
    let x = rect.0 + (rect.2 - source_text::width(label)) * 0.5;
    text(
        ui,
        frame,
        &format!("{id}.label"),
        id,
        (x, rect.1 + 4.0, rect.2, 12.0),
        label,
        TEXT,
    );
    if response.clicked() {
        if let Some(event) = event {
            frame.events.push(event);
        }
    }
    frame.record(
        id,
        parent,
        UiNodeKind::Button,
        rect,
        Vec::new(),
        interaction,
    );
}
pub(super) fn text(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    parent: &str,
    rect: (f32, f32, f32, f32),
    value: &str,
    color: egui::Color32,
) {
    let value = source_text::ellipsize(value, rect.2);
    let size = source_text::paint(
        ui,
        frame.plane,
        frame.rect(rect.0, rect.1, rect.2, rect.3).min,
        &[(&value, color)],
    );
    frame.record(
        id,
        parent,
        UiNodeKind::Text,
        rect,
        vec![UiPaintTrace::Text {
            value: value.clone(),
            role: "tasks.value".into(),
            font_size_centi: 1200,
            color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
        }],
        None,
    );
    frame.observe_text(id, &value, 12.0, size);
}
