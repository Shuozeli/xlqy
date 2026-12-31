mod controls;
mod handles;
mod history;
mod input;
#[cfg(test)]
mod input_focus_tests;
pub(in crate::screen_ui) mod line_layout;
mod log;
mod log_chrome;
mod log_links;
mod name_list;
mod menus;
mod modal;
mod player_menu;
#[cfg(test)]
mod player_menu_tests;
mod system_box;

use bevy_egui::egui;
use xlqy_testkit::UiNodeKind;

use crate::ui;

use super::{HudFrame, BOTTOM_Y};

/// The 清屏 confirmation box (`ChatClear` KmMessageBox), centred.
pub const MODAL_RECT: (f32, f32, f32, f32) = (240.0, 180.0, 317.0, 157.0);

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    world: &ui::WorldSnapshot,
    model: &ui::UiModel,
) {
    frame.record(
        "hud.chat",
        "hud",
        UiNodeKind::Container,
        (0.0, BOTTOM_Y, 568.0, 58.0),
        Vec::new(),
        None,
    );
    controls::draw_channels(ui, frame, model);
    frame.record(
        "hud.chat.target",
        "hud.chat",
        UiNodeKind::Container,
        (116.0, BOTTOM_Y + 43.0, 60.0, 15.0),
        Vec::new(),
        Some("text_input"),
    );
    // The log stands on the bottom panel at the left edge; its sender menu
    // opens at the log's own pointer coordinates, so it shares the placement.
    let log_plane = frame.plane.base().place_chat_log();
    frame.with_plane(log_plane, |frame| {
        log::draw(ui, frame, world, model);
        player_menu::draw(ui, frame, model);
    });
    frame.record(
        "hud.chat.input",
        "hud.chat",
        UiNodeKind::Container,
        (183.0, BOTTOM_Y + 43.0, 320.0, 15.0),
        Vec::new(),
        Some("text_input"),
    );
    controls::draw_actions(ui, frame, model);
    if model.chat_color_menu_open {
        menus::color::draw(ui, frame);
    }
    if model.chat_channel_menu_open {
        menus::channel::draw(ui, frame, model);
    }
    if model.chat_window.phrases_open {
        name_list::draw_phrases(ui, frame);
    }
    history::draw(ui, frame, model);
    name_list::draw_mentions(ui, frame, world, model);
}

pub(in crate::screen_ui) use input::cursor_after_insertion;
pub use input::draw_inputs;
pub(in crate::screen_ui) use log::{chat_color, wheel};
pub use modal::draw_overlay as draw_modal_overlay;
