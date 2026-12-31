#[cfg(test)]
mod tests;
mod friend_row;
#[cfg(test)]
mod presence_tests;
mod row;
mod see_items;
mod sheet_notice;
mod view;

use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

#[allow(clippy::too_many_arguments)]
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &crate::screen_ui::assets::ScreenAssets,
    window: crate::ui::WindowId,
    state: &crate::ui::ViewState,
    world: &crate::ui::WorldSnapshot,
    interactive: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    let mut frame = ScreenFrame::new(plane, interactive, events, trace);
    let source = match window {
        crate::ui::WindowId::Nearby => (490.0, 18.0, 309.0, 376.0),
        crate::ui::WindowId::Team => (490.0, 18.0, 309.0, 376.0),
        crate::ui::WindowId::Friend => (690.0, 190.0, 110.0, 320.0),
        crate::ui::WindowId::UserData => {
            match state.user_data.as_ref().map(|data| &data.inspection_kind) {
                Some(crate::ui::TeamInspectionKind::Equipment) => (0.0, 18.0, 309.0, 376.0),
                Some(crate::ui::TeamInspectionKind::Attributes)
                | Some(crate::ui::TeamInspectionKind::Coordinates) => (0.0, 18.0, 320.0, 400.0),
                _ => (177.0, 218.0, 446.0, 163.0),
            }
        }
        _ => (0.0, 0.0, 0.0, 0.0),
    };
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(source);
    frame.plane = plane;
    let window_rect = plane.rect(source.0, source.1, source.2, source.3);
    egui::Area::new(format!("xlqy.screen.social.{window:?}").into())
        .order(egui::Order::Foreground)
        .interactable(false)
        .fixed_pos(window_rect.min)
        .show(context, |ui| {
            ui.set_min_size(window_rect.size());
            ui.set_max_size(window_rect.size());
            view::draw(ui, &mut frame, assets, window, state, world);
        });
}
