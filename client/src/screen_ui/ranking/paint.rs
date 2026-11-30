use crate::screen_ui::{frame::ScreenFrame, source_text};
use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

pub(super) fn image(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    asset: &str,
    uri: Option<&str>,
    source: (f32, f32, f32, f32),
) {
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let state = if let Some(uri) = uri {
        let image = egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(rect.size());
        let state = match image.load_for_size(ui.ctx(), rect.size()) {
            Ok(egui::load::TexturePoll::Ready { .. }) => "Loaded",
            Ok(egui::load::TexturePoll::Pending { .. }) => "Loading",
            Err(_) => "Failed",
        };
        image.paint_at(ui, rect);
        state
    } else {
        "Missing"
    };
    frame.record(
        id,
        "window.TopTen",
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

pub(super) fn text(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    source: (f32, f32, f32, f32),
    value: &str,
    color: egui::Color32,
) {
    let value = source_text::ellipsize(value, source.2);
    let size = source_text::paint(
        ui,
        frame.plane,
        frame.rect(source.0, source.1, source.2, source.3).min,
        &[(&value, color)],
    );
    frame.record(
        id,
        "window.TopTen",
        UiNodeKind::Text,
        source,
        vec![UiPaintTrace::Text {
            role: "ranking.text".into(),
            value: value.clone(),
            color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
            font_size_centi: 1200,
        }],
        None,
    );
    frame.observe_text(id, &value, 12.0, size);
}

pub(super) fn button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    source: (f32, f32, f32, f32),
    selected: bool,
    event: xlqy_core::UiEvent,
) {
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    if selected {
        // KmUiListBox: 12px filled selection, GmDrawAlphaRect alpha 15/32.
        ui.painter().rect_filled(
            frame.rect(source.0, source.1, source.2, 12.0),
            0.0,
            egui::Color32::from_rgba_unmultiplied(0, 255, 0, 120),
        );
    }
    if frame.interact(ui, id, rect).clicked() {
        frame.events.push(event);
    }
    frame.record(
        id,
        "window.TopTen",
        UiNodeKind::Button,
        source,
        Vec::new(),
        Some("typed_ui_event"),
    );
    frame.resolve_geometry(id, Some(source), Some(source));
}
