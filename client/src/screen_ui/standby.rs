//! Game-screen standby while the authoritative world is not yet usable.
//!
//! The source client loads maps synchronously in `KmGame::LoadMap`
//! (GameMain.cpp:353) and shows no loading screen; every pre-game wait is a
//! `GpTitle->ShowMessage` handled by the session screens. The desktop build
//! bundles all assets locally, so this surface is only a black backdrop that
//! swallows input for the frame or two between `EnteredGame` and the first
//! character snapshot. A stalled connection is a real server state and keeps
//! one static line of text; nothing here animates or mentions asset loading.
//!
//! While the last world is still on screen (a stalled link or an automatic
//! reconnect, source `KmGame::OnDisconnect`), the standby only dims it and
//! shows the session message over it, never a black screen.

use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiRenderTree};

pub const CONNECTION_STALLED: &str = "连接已断开，请检查网络后重试";

/// The only text the standby surface may show for a connection state.
pub fn message(status: crate::ConnStatus) -> Option<&'static str> {
    match status {
        crate::ConnStatus::Lost => Some(CONNECTION_STALLED),
        crate::ConnStatus::Connecting | crate::ConnStatus::Live => None,
    }
}

/// The standby text: the session's reconnect message wins over the link state.
pub fn text<'a>(
    status: crate::runtime::inbox::ConnStatus,
    reconnect: Option<&'a str>,
) -> Option<&'a str> {
    reconnect
        .filter(|text| !text.is_empty())
        .or(message(status))
}

/// The backdrop: a dim veil over a world still on screen, else black.
pub fn backdrop(world_visible: bool) -> egui::Color32 {
    if world_visible {
        egui::Color32::from_black_alpha(96)
    } else {
        egui::Color32::BLACK
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    status: crate::ConnStatus,
    reconnect: Option<&str>,
    world_visible: bool,
    interactive: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    let mut frame = ScreenFrame::new(plane, interactive, events, trace);
    frame.record(
        "screen.standby",
        "ui.screen-tree",
        UiNodeKind::Window,
        (0.0, 0.0, 800.0, 600.0),
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame.interactive_rects.push(plane.rect);
    let message = text(status, reconnect);
    egui::Area::new("xlqy.screen.standby".into())
        .order(egui::Order::Tooltip)
        .fixed_pos(plane.origin)
        .show(context, |ui| {
            ui.set_min_size(plane.rect.size());
            ui.painter()
                .rect_filled(plane.rect, 0.0, backdrop(world_visible));
            if let Some(message) = message {
                let band = egui::Rect::from_center_size(
                    plane.rect.center(),
                    egui::vec2(360.0 * plane.scale, 40.0 * plane.scale),
                );
                ui.painter().rect_filled(
                    band,
                    2.0,
                    egui::Color32::from_rgba_unmultiplied(0, 12, 12, 220),
                );
                ui.painter().text(
                    plane.rect.center(),
                    egui::Align2::CENTER_CENTER,
                    message,
                    crate::screen_ui::fonts::source(plane.scale),
                    egui::Color32::WHITE,
                );
            }
        });
}

/// The banner over a world that stays on screen and usable: a stalled link
/// or a running automatic reconnect. `None` while the link is live or no
/// world is on screen (the full standby covers that).
pub fn banner<'a>(
    status: crate::runtime::inbox::ConnStatus,
    reconnect: Option<&'a str>,
    world_visible: bool,
) -> Option<&'a str> {
    world_visible.then(|| text(status, reconnect)).flatten()
}

/// What lies over the windows while the server is awaited: the notice of a
/// click without an answer yet, and [`banner`] as one small line at the top of
/// the screen. Neither dims the world nor captures input.
pub fn draw_banner(
    context: &egui::Context,
    plane: SourcePlane,
    message: Option<&str>,
    trace: &mut UiRenderTree,
) {
    super::answer_note::draw(context, plane, crate::runtime::latency::answers::note(), trace);
    let Some(message) = message else {
        return;
    };
    let (mut interactive, mut events) = (Vec::new(), Vec::new());
    let mut frame = ScreenFrame::new(plane, &mut interactive, &mut events, trace);
    let source = (300.0, 4.0, 200.0, 20.0);
    frame.record(
        "screen.reconnect-banner",
        "ui.screen-tree",
        UiNodeKind::Text,
        source,
        Vec::new(),
        None,
    );
    let band = frame.rect(source.0, source.1, source.2, source.3);
    egui::Area::new("xlqy.screen.reconnect-banner".into())
        .order(egui::Order::Tooltip)
        .fixed_pos(band.min)
        .interactable(false)
        .show(context, |ui| {
            ui.painter().rect_filled(
                band,
                2.0,
                egui::Color32::from_rgba_unmultiplied(0, 12, 12, 200),
            );
            ui.painter().text(
                band.center(),
                egui::Align2::CENTER_CENTER,
                message,
                crate::screen_ui::fonts::source(plane.scale),
                egui::Color32::from_rgb(255, 230, 120),
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handshake_states_show_no_loading_text() {
        // Arrange
        let states = [crate::ConnStatus::Connecting, crate::ConnStatus::Live];

        // Act
        let messages = states.map(message);

        // Assert
        assert_eq!(messages, [None, None]);
    }

    #[test]
    fn stalled_connection_keeps_one_static_line() {
        // Arrange
        let status = crate::ConnStatus::Lost;

        // Act
        let text = message(status);

        // Assert
        assert_eq!(text, Some(CONNECTION_STALLED));
    }

    #[test]
    fn a_world_on_screen_gets_a_banner_not_the_standby() {
        // Arrange
        let reconnect = Some("连接中断，正在重连…");

        // Act
        let shown = (
            banner(crate::ConnStatus::Connecting, reconnect, true),
            banner(crate::ConnStatus::Live, None, true),
            banner(crate::ConnStatus::Lost, reconnect, false),
        );

        // Assert
        assert_eq!(shown, (reconnect, None, None));
    }

    #[test]
    fn reconnect_message_replaces_the_stalled_line() {
        // Arrange
        let reconnect = Some("连接中断，正在重连…");

        // Act
        let shown = text(crate::ConnStatus::Lost, reconnect);

        // Assert
        assert_eq!(shown, reconnect);
    }

    #[test]
    fn a_world_on_screen_is_dimmed_not_blacked_out() {
        // Arrange
        let world_visible = true;

        // Act
        let fill = backdrop(world_visible);

        // Assert
        assert!(fill.a() < 255);
        assert_eq!(backdrop(false), egui::Color32::BLACK);
    }
}
