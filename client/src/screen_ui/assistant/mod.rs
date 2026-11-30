mod basic;
mod chat;
mod filters;
mod items;
mod medicine;
mod protection;
mod skills;
mod source_controls;
mod statistics;
mod tasks;
mod view;
mod window;

#[cfg(test)]
mod i18n_en_tests;
#[cfg(test)]
mod placement_tests;
#[cfg(test)]
mod skill_page_tests;
#[cfg(test)]
mod tests;

use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

/// The window rect, title bar included, at a stored window position.
pub(crate) fn window_rect([x, y]: [i32; 2]) -> crate::screen_ui::root::SourceRect {
    (x as f32, y as f32 - 18.0, 435.0, 384.0)
}

/// 界面缩放 (design doc decision 37) for the movable window (title bar
/// included): placed about its own centre, so dragging it never jumps.
pub(crate) fn window_plane(plane: SourcePlane, position: [i32; 2]) -> SourcePlane {
    plane.place_movable_window(window_rect(position))
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    world: &crate::ui::WorldSnapshot,
    data: &crate::ui::AssistantView,
    interactive: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    let plane = window_plane(plane, data.window.position);
    let mut frame = ScreenFrame::new(plane, interactive, events, trace);
    view::draw(context, &mut frame, world, data);
}
