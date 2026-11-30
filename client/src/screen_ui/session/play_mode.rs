//! Desktop-shell play-mode line on the login screen: a dim "当前：联网版"
//! note and a deliberately small button that relaunches in the other mode.
//! Drawn only when the desktop shell reported a play mode.

use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use super::frame::SessionFrame;

/// Bottom-right corner of the 800×600 login plane, clear of the login panel.
pub(super) const MODE_RECT: (f32, f32, f32, f32) = (650.0, 574.0, 84.0, 16.0);
pub(super) const SWITCH_RECT: (f32, f32, f32, f32) = (738.0, 573.0, 52.0, 18.0);

pub fn draw(ui: &mut egui::Ui, frame: &mut SessionFrame<'_>, state: &xlqy_app::SessionState) {
    let Some(mode) = state.play_mode else {
        return;
    };
    let value = xlqy_core::tr!("当前：{}", mode.label());
    ui.painter().text(
        frame.rect(MODE_RECT).right_center(),
        egui::Align2::RIGHT_CENTER,
        &value,
        crate::screen_ui::fonts::source(frame.plane.scale),
        egui::Color32::from_rgba_unmultiplied(220, 214, 190, 150),
    );
    frame.record(
        "session.login.play-mode",
        "session.login",
        UiNodeKind::Text,
        MODE_RECT,
        vec![UiPaintTrace::Text {
            value,
            role: "session.play-mode".into(),
            font_size_centi: 1200,
            color: "ui.dim".into(),
        }],
        None,
    );
    frame.button(
        ui,
        "session.login.play-mode-switch",
        "session.login",
        SWITCH_RECT,
        mode.other().label(),
        true,
        false,
        xlqy_app::SessionEvent::SwitchPlayMode,
    );
}
