use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use crate::screen_ui::{frame::ScreenFrame, source_text};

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
        paint_uri(ui, frame, uri, rect);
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

pub(super) fn paint_uri(
    ui: &egui::Ui,
    frame: &ScreenFrame<'_>,
    uri: &str,
    rect: (f32, f32, f32, f32),
) {
    let rect = frame.rect(rect.0, rect.1, rect.2, rect.3);
    egui::Image::from_uri(uri)
        .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
        .fit_to_exact_size(rect.size())
        .paint_at(ui, rect);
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
            role: "npc-search.value".into(),
            font_size_centi: 1200,
            color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
        }],
        None,
    );
    frame.observe_text(id, &value, 12.0, size);
}
