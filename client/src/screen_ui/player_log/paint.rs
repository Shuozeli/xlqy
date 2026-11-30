use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use super::layout::PARENT;
use crate::screen_ui::{frame::ScreenFrame, source_text};

/// Paint `uri` (optionally only its `uv` part) at a source rectangle.
pub(super) fn image(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    asset: &str,
    uri: Option<&str>,
    source: (f32, f32, f32, f32),
    uv: Option<egui::Rect>,
) {
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let state = uri.map_or("Missing", |uri| {
        let image = egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .uv(uv.unwrap_or(egui::Rect::from_min_max(
                egui::Pos2::ZERO,
                egui::pos2(1.0, 1.0),
            )))
            .fit_to_exact_size(rect.size());
        let state = match image.load_for_size(ui.ctx(), rect.size()) {
            Ok(egui::load::TexturePoll::Ready { .. }) => "Loaded",
            Ok(egui::load::TexturePoll::Pending { .. }) => "Loading",
            Err(_) => "Failed",
        };
        image.paint_at(ui, rect);
        state
    });
    frame.record(
        id,
        PARENT,
        UiNodeKind::Image,
        source,
        vec![UiPaintTrace::Image {
            asset_id: asset.into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.resolve_geometry(id, Some(source), None);
    frame.observe_image(id, uri.unwrap_or_default().into(), state);
}

/// One `GpDotFont` line, ellipsized to the source width.
pub(super) fn text(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    source: (f32, f32, f32, f32),
    value: &str,
    color: egui::Color32,
) {
    let value = source_text::ellipsize(value, source.2);
    let pen = frame.rect(source.0, source.1, source.2, source.3).min;
    let size = source_text::paint(ui, frame.plane, pen, &[(&value, color)]);
    frame.record(
        id,
        PARENT,
        UiNodeKind::Text,
        source,
        vec![UiPaintTrace::Text {
            role: "player-log.text".into(),
            value: value.clone(),
            color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
            font_size_centi: 1200,
        }],
        None,
    );
    frame.observe_text(id, &value, 12.0, size);
}

/// A click target; `selected` paints the KmUiListBox 12px selection.
pub(super) fn button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    source: (f32, f32, f32, f32),
    selected: bool,
    event: xlqy_core::UiEvent,
) {
    if selected {
        ui.painter().rect_filled(
            frame.rect(source.0, source.1, source.2, 12.0),
            0.0,
            egui::Color32::from_rgba_unmultiplied(0, 255, 0, 120),
        );
    }
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    if frame.interact(ui, id, rect).clicked() {
        frame.events.push(event);
    }
    frame.record(
        id,
        PARENT,
        UiNodeKind::Button,
        source,
        Vec::new(),
        Some("typed_ui_event"),
    );
    frame.resolve_geometry(id, Some(source), Some(source));
}
