mod layout;
mod paint;
mod scrollbar;
#[cfg(test)]
mod tests;
mod view;

use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_core::{ranking::RankingView, UiEvent};
use xlqy_testkit::UiRenderTree;

pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &ScreenAssets,
    data: &RankingView,
    interactive: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(layout::WINDOW);
    let mut frame = ScreenFrame::new(plane, interactive, events, trace);
    let rect = frame.rect(
        layout::WINDOW.0,
        layout::WINDOW.1,
        layout::WINDOW.2,
        layout::WINDOW.3,
    );
    egui::Area::new("xlqy.screen.ranking".into())
        .order(egui::Order::Foreground)
        .interactable(false)
        .fixed_pos(rect.min)
        .show(context, |ui| {
            ui.set_min_size(rect.size());
            view::draw(ui, &mut frame, assets, data);
        });
}
