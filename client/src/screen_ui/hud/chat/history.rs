use bevy_egui::egui;
use xlqy_testkit::UiNodeKind;

use crate::ui::{ChatHistoryKind, UiEvent, UiModel};

use super::super::HudFrame;

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, model: &UiModel) {
    let Some(kind) = model.chat_history_menu else {
        return;
    };
    let (id, source, entries) = match kind {
        ChatHistoryKind::Target => (
            "hud.chat.history.target",
            (115.0, 438.0, 65.0, 140.0),
            &model.chat_target_history,
        ),
        ChatHistoryKind::Draft => (
            "hud.chat.history.draft",
            (182.0, 438.0, 325.0, 140.0),
            &model.chat_draft_history,
        ),
    };
    let panel = frame.rect(source.0, source.1, source.2, source.3);
    frame.interactive_rects.push(panel);
    ui.painter().rect_filled(
        panel,
        0.0,
        egui::Color32::from_rgba_unmultiplied(0, 0, 0, 220),
    );
    ui.painter().rect_stroke(
        panel,
        0.0,
        egui::Stroke::new(frame.plane.scale, egui::Color32::BLACK),
        egui::StrokeKind::Inside,
    );
    frame.record(
        id,
        "hud.chat",
        UiNodeKind::Panel,
        source,
        Vec::new(),
        Some("typed_ui_event"),
    );

    let scroll_id = egui::Id::new(format!("{id}.scroll"));
    let max_scroll = entries.len().saturating_sub(10);
    let mut scroll = ui
        .ctx()
        .data_mut(|d| d.get_temp::<usize>(scroll_id).unwrap_or(0))
        .min(max_scroll);
    let wheel = ui.input(|i| {
        i.pointer
            .hover_pos()
            .filter(|p| panel.contains(*p))
            .map(|_| i.smooth_scroll_delta.y)
            .unwrap_or(0.0)
    });
    if wheel > 0.0 {
        scroll = scroll.saturating_sub(1);
    } else if wheel < 0.0 {
        scroll = (scroll + 1).min(max_scroll);
    }
    ui.ctx().data_mut(|d| d.insert_temp(scroll_id, scroll));

    for (visible_idx, (index, value)) in entries
        .iter()
        .enumerate()
        .skip(scroll)
        .take(10)
        .enumerate()
    {
        let row_source = (source.0, source.1 + visible_idx as f32 * 14.0, source.2, 14.0);
        let row = frame.rect(row_source.0, row_source.1, row_source.2, row_source.3);
        let semantic = format!("{id}.row.{index}");
        let response = frame.interact(ui, &semantic, row);
        ui.painter().text(
            row.left_center() + egui::vec2(2.0 * frame.plane.scale, 0.0),
            egui::Align2::LEFT_CENTER,
            value,
            crate::screen_ui::fonts::source(frame.plane.scale),
            if response.hovered() {
                egui::Color32::YELLOW
            } else {
                egui::Color32::GREEN
            },
        );
        if response.clicked() {
            frame
                .events
                .push(UiEvent::ChatHistorySelected { kind, index });
        }
        frame.record(
            semantic,
            id,
            UiNodeKind::Button,
            row_source,
            Vec::new(),
            Some("typed_ui_event"),
        );
    }

    if ui.input(|input| input.pointer.any_pressed())
        && ui
            .input(|input| input.pointer.interact_pos())
            .is_some_and(|position| !panel.contains(position))
    {
        frame.events.push(UiEvent::ChatHistoryClosed);
    }
}
