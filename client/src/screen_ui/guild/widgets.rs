//! Guild window paint primitives: selectable rows, source text, images and
//! image buttons, each recorded into the semantic UI trace.
use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use super::{assets, view::TEXT};
use crate::{
    screen_ui::{frame::ScreenFrame, source_text},
    ui,
};

pub(super) fn selectable(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    selected: bool,
    event: ui::UiEvent,
) {
    let response = frame.interact(ui, id, frame.rect(rect.0, rect.1, rect.2, rect.3));
    if selected {
        ui.painter().rect_filled(
            frame.rect(rect.0, rect.1, rect.2, rect.3),
            0.0,
            egui::Color32::from_rgba_unmultiplied(51, 140, 191, 89),
        );
    }
    if response.clicked() {
        frame.events.push(event);
    }
    frame.record(
        id,
        "window.Guild",
        UiNodeKind::Button,
        rect,
        Vec::new(),
        Some("typed_ui_event"),
    );
    frame.resolve_geometry(id, None, Some(rect));
}

pub(super) fn text(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    value: &str,
    color: egui::Color32,
    role: &str,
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
        "window.Guild",
        UiNodeKind::Text,
        rect,
        vec![UiPaintTrace::Text {
            value: value.clone(),
            role: role.into(),
            font_size_centi: 1200,
            color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
        }],
        None,
    );
    frame.observe_text(id, &value, 12.0, size);
    frame.resolve_geometry(id, Some(rect), None);
}

pub(super) fn centered_text(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    rect: (f32, f32, f32, f32),
    value: &str,
) {
    let x = rect.0 + ((rect.2 - source_text::width(value)) * 0.5).max(0.0);
    let y = rect.1 + 4.0;
    source_text::paint(
        ui,
        frame.plane,
        frame.rect(x, y, 1.0, 1.0).min,
        &[(value, TEXT)],
    );
    let button_id = frame
        .trace
        .nodes
        .last()
        .map(|node| node.id.clone())
        .unwrap_or_default();
    for (index, glyph) in source_text::glyph_rects(value, x, y)
        .into_iter()
        .enumerate()
    {
        frame.record(
            format!("{button_id}.glyph.{index}"),
            &button_id,
            UiNodeKind::Text,
            glyph,
            Vec::new(),
            None,
        );
        let glyph_id = format!("{button_id}.glyph.{index}");
        frame.resolve_geometry(&glyph_id, Some(glyph), None);
    }
}

pub(super) fn image(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    parent: &str,
    uri: String,
    asset_id: &str,
    rect: (f32, f32, f32, f32),
    native: [u32; 2],
) {
    let state = assets::paint(ui, uri.clone(), frame.rect(rect.0, rect.1, rect.2, rect.3));
    frame.record(
        id,
        parent,
        UiNodeKind::Image,
        rect,
        vec![UiPaintTrace::Image {
            asset_id: asset_id.into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.observe_image(id, uri, state);
    frame.observe_image_size(id, native);
    frame.resolve_geometry(id, Some(rect), None);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn image_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    uri_fn: fn(&str, usize) -> String,
    asset: &str,
    hit: (f32, f32, f32, f32),
    paint: (f32, f32, f32, f32),
    native: [u32; 2],
    event: ui::UiEvent,
) {
    let response = frame.interact(ui, id, frame.rect(hit.0, hit.1, hit.2, hit.3));
    let uri = uri_fn(asset, usize::from(response.is_pointer_button_down_on()));
    let state = assets::paint(
        ui,
        uri.clone(),
        frame.rect(paint.0, paint.1, paint.2, paint.3),
    );
    if response.clicked() {
        frame.events.push(event);
    }
    frame.record(
        id,
        "window.Guild",
        UiNodeKind::Button,
        hit,
        vec![UiPaintTrace::Image {
            asset_id: format!("guild-{asset}"),
            mode: UiImageMode::Exact,
        }],
        Some("typed_ui_event"),
    );
    frame.observe_image(id, uri, state);
    frame.observe_image_size(id, native);
    frame.resolve_geometry(id, Some(paint), Some(hit));
}
