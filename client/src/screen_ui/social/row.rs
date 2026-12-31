//! One line of a list in the social windows.
use super::view::{text, TEXT};
use crate::screen_ui::frame::ScreenFrame;
use crate::ui::UiEvent;
use bevy_egui::egui;
use xlqy_testkit::UiNodeKind;

/// The name of somebody who is not in the game.
pub(super) const OFFLINE: egui::Color32 = egui::Color32::from_rgb(135, 135, 135);

pub(super) fn row(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    label: &str,
    selected: bool,
    event: UiEvent,
) {
    colored_row(ui, frame, id, rect, (label, TEXT), selected, event);
}

pub(super) fn colored_row(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    (label, color): (&str, egui::Color32),
    selected: bool,
    event: UiEvent,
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
    text(
        ui,
        frame,
        &format!("{id}.label"),
        id,
        (rect.0 + 4.0, rect.1 + 3.0, rect.2 - 8.0, 12.0),
        label,
        color,
    );
    frame.record(
        id,
        "ui.social",
        UiNodeKind::Button,
        rect,
        Vec::new(),
        Some("typed_ui_event"),
    );
}
