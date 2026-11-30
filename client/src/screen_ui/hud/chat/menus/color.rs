use bevy_egui::egui;
use xlqy_testkit::UiNodeKind;

use crate::ui;

use super::super::{log::chat_color, HudFrame};

pub(crate) fn draw(ui: &mut egui::Ui, frame: &mut HudFrame<'_>) {
    let panel = frame.rect(538.0, 432.0, 70.0, 105.0);
    ui.painter()
        .rect_filled(panel, 0.0, egui::Color32::from_rgb(12, 27, 29));
    frame.interactive_rects.push(panel);
    frame.record(
        "hud.chat.color-menu",
        "hud.chat",
        UiNodeKind::Window,
        (538.0, 432.0, 70.0, 105.0),
        Vec::new(),
        Some("typed_ui_event"),
    );
    for row in 0..7usize {
        for column in 0..4usize {
            let index = column + row * 4;
            let source = (
                544.0 + column as f32 * 15.0,
                432.0 + row as f32 * 15.0,
                15.0,
                15.0,
            );
            let rect = frame.rect(source.0, source.1, source.2, source.3);
            let id = format!("hud.chat.color-menu.{index}");
            if frame.interact(ui, &id, rect).clicked() {
                frame
                    .events
                    .push(ui::UiEvent::ChatColorSelected(index as u8));
            }
            ui.painter()
                .rect_filled(rect.shrink(frame.plane.scale), 0.0, chat_color(index as u8));
            frame.record(
                id,
                "hud.chat.color-menu",
                UiNodeKind::Button,
                source,
                Vec::new(),
                Some("typed_ui_event"),
            );
        }
    }
    let clicked_outside = ui.input(|input| {
        input.pointer.any_click()
            && input
                .pointer
                .latest_pos()
                .is_some_and(|position| !panel.contains(position))
    });
    if clicked_outside {
        frame.events.push(ui::UiEvent::ChatColorMenu);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen_ui::root::SourcePlane;

    #[test]
    fn color_menu_dismisses_when_clicking_outside_panel() {
        let ctx = egui::Context::default();
        let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 600.0),
        ));
        let outside = egui::pos2(100.0, 100.0);
        let mut last_events = Vec::new();
        for pressed in [true, false] {
            let mut input = egui::RawInput::default();
            input.events.push(egui::Event::PointerMoved(outside));
            input.events.push(egui::Event::PointerButton {
                pos: outside,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            let mut interactive = Vec::new();
            let mut events = Vec::new();
            let mut trace = xlqy_testkit::UiRenderTree::default();
            let _ = ctx.run_ui(input, |ui| {
                let mut frame = HudFrame::new(plane, &mut interactive, &mut events, &mut trace);
                draw(ui, &mut frame);
            });
            last_events = events;
        }
        assert!(matches!(
            last_events.as_slice(),
            [ui::UiEvent::ChatColorMenu]
        ));
    }
}
