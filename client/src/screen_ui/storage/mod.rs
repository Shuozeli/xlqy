mod controls;
mod layout;
mod tests;
mod view;

use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, root::SourcePlane};

#[allow(clippy::too_many_arguments)]
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &ScreenAssets,
    world: &crate::ui::WorldSnapshot,
    storage: &crate::ui::StorageView,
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
    egui::Area::new("xlqy.screen.storage".into())
        .order(egui::Order::Foreground)
        .interactable(false)
        .fixed_pos(window_rect.min)
        .show(context, |ui| {
            ui.set_min_size(window_rect.size());
            view::draw(ui, &mut frame, assets, world, storage);
        });
}
