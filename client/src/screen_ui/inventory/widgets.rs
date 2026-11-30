//! Inventory paint primitives: toolbar buttons, images, image buttons and
//! source text, each recorded into the semantic UI trace.
use bevy_egui::egui;
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use crate::screen_ui::{frame::ScreenFrame, source_text};

use super::view::TEXT;

pub(super) fn action_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: Option<&str>,
    asset: &str,
    id: &str,
    rect: (f32, f32, f32, f32),
    label: &str,
    enabled: bool,
    event: UiEvent,
) {
    let response = frame.interact(ui, id, frame.rect(rect.0, rect.1, rect.2, rect.3));
    let observed = paint_observed(
        ui,
        uri,
        frame.rect(rect.0, rect.1, rect.2, rect.3),
        if enabled {
            egui::Color32::WHITE
        } else {
            egui::Color32::from_gray(100)
        },
    );
    centered_text(
        ui,
        frame,
        &format!("{id}.label"),
        rect,
        label,
        if enabled {
            TEXT
        } else {
            egui::Color32::from_gray(100)
        },
    );
    if enabled && response.clicked() {
        frame.events.push(event);
    }
    frame.record(
        id,
        "inventory.toolbar",
        UiNodeKind::Button,
        rect,
        vec![UiPaintTrace::Image {
            asset_id: asset.into(),
            mode: xlqy_testkit::UiImageMode::Exact,
        }],
        Some("typed_ui_event"),
    );
    if let Some((uri, state)) = observed {
        frame.observe_image(id, uri, state);
    }
    frame.resolve_geometry(id, Some(rect), Some(rect));
}

pub(super) fn image(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: Option<&str>,
    id: &str,
    asset: &str,
    rect: (f32, f32, f32, f32),
) {
    let observed = paint_observed(
        ui,
        uri,
        frame.rect(rect.0, rect.1, rect.2, rect.3),
        egui::Color32::WHITE,
    );
    frame.record(
        id,
        "window.Inventory",
        UiNodeKind::Image,
        rect,
        vec![UiPaintTrace::Image {
            asset_id: asset.into(),
            mode: xlqy_testkit::UiImageMode::Exact,
        }],
        None,
    );
    if let Some((uri, state)) = observed {
        frame.observe_image(id, uri, state);
    }
    frame.resolve_geometry(id, Some(rect), None);
}

pub(super) fn image_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: Option<&str>,
    id: &str,
    asset: &str,
    rect: (f32, f32, f32, f32),
    event: UiEvent,
) {
    let response = frame.interact(ui, id, frame.rect(rect.0, rect.1, rect.2, rect.3));
    let observed = paint_observed(
        ui,
        uri,
        frame.rect(rect.0, rect.1, rect.2, rect.3),
        egui::Color32::WHITE,
    );
    if response.clicked() {
        frame.events.push(event);
    }
    frame.record(
        id,
        "window.Inventory",
        UiNodeKind::Button,
        rect,
        vec![UiPaintTrace::Image {
            asset_id: asset.into(),
            mode: xlqy_testkit::UiImageMode::Exact,
        }],
        Some("typed_ui_event"),
    );
    if let Some((uri, state)) = observed {
        frame.observe_image(id, uri, state);
    }
    frame.resolve_geometry(id, Some(rect), Some(rect));
}

fn paint_observed(
    ui: &egui::Ui,
    uri: Option<&str>,
    rect: egui::Rect,
    tint: egui::Color32,
) -> Option<(String, &'static str)> {
    let uri = uri?;
    paint(ui, uri, rect, tint);
    let state = match ui.ctx().try_load_texture(
        uri,
        crate::screen_ui::root::sampling::ui_texture_options(),
        egui::load::SizeHint::default(),
    ) {
        Ok(egui::load::TexturePoll::Ready { .. }) => "Loaded",
        Ok(egui::load::TexturePoll::Pending { .. }) => "Loading",
        Err(_) => "Failed",
    };
    Some((uri.to_owned(), state))
}

fn paint(ui: &egui::Ui, uri: &str, rect: egui::Rect, tint: egui::Color32) {
    egui::Image::from_uri(uri)
        .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
        .tint(tint)
        .fit_to_exact_size(rect.size())
        .paint_at(ui, rect);
}

pub(super) fn text(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    value: &str,
    color: egui::Color32,
) {
    let size = source_text::paint(
        ui,
        frame.plane,
        frame.rect(rect.0, rect.1, rect.2, rect.3).min,
        &[(value, color)],
    );
    frame.record(
        id,
        "window.Inventory",
        UiNodeKind::Text,
        rect,
        vec![UiPaintTrace::Text {
            value: value.into(),
            role: "inventory.value".into(),
            font_size_centi: 1200,
            color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
        }],
        None,
    );
    frame.observe_text(id, value, 12.0, size);
}

pub(super) fn centered_text(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    value: &str,
    color: egui::Color32,
) {
    let x = rect.0 + ((rect.2 - source_text::width(value)) * 0.5).max(0.0);
    text(ui, frame, id, (x, rect.1 + 4.0, rect.2, 12.0), value, color);
}
