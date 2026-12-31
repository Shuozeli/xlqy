//! 「请稍等」 while the chosen character enters the game.

use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

use super::{assets, frame::SessionFrame};
use crate::screen_ui::root::SourcePlane;

pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    state: &xlqy_app::SessionState,
    interactive: &mut Vec<egui::Rect>,
    events: &mut Vec<xlqy_app::SessionEvent>,
    trace: &mut UiRenderTree,
) {
    egui::Area::new("xlqy.session.wait".into())
        .order(egui::Order::Tooltip)
        .fixed_pos(plane.origin)
        .show(context, |ui| {
            ui.set_min_size(plane.rect.size());
            let mut frame = SessionFrame::new(plane, interactive, events, trace);
            frame.image(
                ui,
                "session.wait.background",
                "session.wait",
                "session-background",
                assets::background(if state.screen == xlqy_app::SessionScreen::Connecting {
                    "login"
                } else {
                    "select"
                }),
                (0.0, 0.0, 800.0, 600.0),
            );
            let rect = frame.rect((220.0, 280.0, 360.0, 40.0));
            ui.painter().rect_filled(
                rect,
                2.0,
                egui::Color32::from_rgba_unmultiplied(0, 12, 12, 220),
            );
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                &state.status,
                crate::screen_ui::fonts::source(plane.scale),
                egui::Color32::WHITE,
            );
            frame.button(
                ui,
                "session.wait.cancel",
                "session.wait",
                (363.0, 330.0, 74.0, 20.0),
                xlqy_core::tr!("取消"),
                true,
                false,
                xlqy_app::SessionEvent::BackToLogin,
            );
        });
}
