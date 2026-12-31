use bevy_egui::egui;
use xlqy_testkit::UiNodeKind;

use crate::ui::{ChatPlayerAction, UiEvent, UiModel};

use super::super::HudFrame;

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, model: &UiModel) {
    if model.chat_player_menu.is_none() {
        return;
    }
    let height = 15.0 * ChatPlayerAction::ALL.len() as f32;
    let panel_source = (
        // Keep the sender menu inside the 800px plane even when the chat window is dragged right.
        f32::from(model.chat_player_menu_anchor[0]).clamp(0.0, 800.0 - 40.0),
        // A name low in the window must not push the menu off the screen.
        f32::from(model.chat_player_menu_anchor[1]).clamp(0.0, 598.0 - height),
        40.0,
        height,
    );
    let panel = frame.rect(panel_source.0, panel_source.1, panel_source.2, panel_source.3);
    // Above the windows: a name in the chat popup opens it too.
    egui::Area::new("xlqy.hud.chat-player-menu".into())
        .order(egui::Order::Tooltip)
        .interactable(false)
        .fixed_pos(panel.min)
        .default_size(panel.size())
        .show(&ui.ctx().clone(), |ui| {
            ui.set_min_size(panel.size());
            draw_items(ui, frame, panel, panel_source);
        });
}

fn draw_items(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, panel: egui::Rect, panel_source: (f32, f32, f32, f32)) {
    ui.painter()
        .rect_filled(panel, 0.0, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 220));
    ui.painter()
        .rect_stroke(panel, 0.0, egui::Stroke::new(1.0, egui::Color32::BLACK), egui::StrokeKind::Inside);
    frame.record(
        "hud.chat.player-menu",
        "hud.chat-log",
        UiNodeKind::Panel,
        panel_source,
        Vec::new(),
        Some("source_chat_menu"),
    );

    for (index, action) in ChatPlayerAction::ALL.into_iter().enumerate() {
        let source = (
            panel_source.0,
            panel_source.1 + index as f32 * 15.0,
            40.0,
            15.0,
        );
        let rect = frame.rect(source.0, source.1, source.2, source.3);
        let response = frame.interact(ui, &format!("hud.chat.player-menu.{index}"), rect);
        let color = if response.hovered() {
            egui::Color32::YELLOW
        } else {
            egui::Color32::from_rgb(250, 250, 250)
        };
        ui.painter().text(
            frame
                .rect(source.0 + 8.0, source.1 + 1.0, 24.0, 12.0)
                .left_top(),
            egui::Align2::LEFT_TOP,
            action.label(),
            crate::screen_ui::fonts::source(frame.plane.scale),
            color,
        );
        ui.painter().line_segment(
            [
                rect.left_top(),
                egui::pos2(rect.right() - frame.plane.scale, rect.top()),
            ],
            egui::Stroke::new(frame.plane.scale, egui::Color32::BLACK),
        );
        if response.clicked() {
            frame.events.push(UiEvent::ChatPlayerAction(action));
        }
        frame.record(
            format!("hud.chat.player-menu.{index}"),
            "hud.chat.player-menu",
            UiNodeKind::Button,
            source,
            Vec::new(),
            Some("typed_ui_event"),
        );
    }

    if ui.input(|input| input.pointer.any_pressed())
        && ui
            .input(|input| input.pointer.interact_pos())
            .is_some_and(|position| !panel.contains(position))
    {
        frame.events.push(UiEvent::ChatPlayerMenuClosed);
    }
}
