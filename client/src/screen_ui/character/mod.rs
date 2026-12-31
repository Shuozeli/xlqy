mod assets;
mod contract;
mod layout;
pub mod model;
mod view;
#[cfg(test)]
pub(in crate::screen_ui) use layout::WINDOW;

pub(crate) use assets::portrait_uri;
pub use contract::source_geometry_contract;

use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};

#[cfg(test)]
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    character: &crate::ui::CharacterView,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    draw_with_v3(
        context,
        plane,
        character,
        None,
        interactive_rects,
        events,
        trace,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_with_v3(
    context: &egui::Context,
    plane: SourcePlane,
    character: &crate::ui::CharacterView,
    mut v3_hud: Option<&mut crate::screen_ui::v3_panels::V3HudState>,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(layout::WINDOW);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let window_rect = plane.rect(
        layout::WINDOW.0,
        layout::WINDOW.1,
        layout::WINDOW.2,
        layout::WINDOW.3,
    );
    egui::Area::new("xlqy.screen.character".into())
        .order(egui::Order::Foreground)
        .interactable(false)
        .fixed_pos(window_rect.min)
        .show(context, |ui| {
            ui.set_min_size(window_rect.size());
            ui.set_max_size(window_rect.size());
            view::draw(ui, &mut frame, character, v3_hud.as_deref_mut());
        });
}
