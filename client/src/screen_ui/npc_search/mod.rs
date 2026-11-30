mod layout;
mod paint;
mod view;

use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, root::SourcePlane};

pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &ScreenAssets,
    data: &crate::ui::NpcSearchView,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(layout::WINDOW);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let window = layout::WINDOW;
    let rect = frame.rect(window.0, window.1, window.2, window.3);
    egui::Area::new("xlqy.screen.npc-search".into())
        .order(egui::Order::Foreground)
        .interactable(false)
        .fixed_pos(rect.min)
        .show(context, |ui| {
            ui.set_min_size(rect.size());
            view::draw(ui, &mut frame, assets, data);
        });
}
