//! 日志 window: the server-kept event log over the `core::player_log`
//! projection, in the original TopTen window chrome (no new art).

mod layout;
mod paint;
#[cfg(test)]
mod tests;
mod view;

use bevy_egui::egui;
use xlqy_core::{player_log::PlayerLogView, UiEvent};
use xlqy_testkit::UiRenderTree;

use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, root::SourcePlane};

pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &ScreenAssets,
    data: Option<&PlayerLogView>,
    interactive: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    let Some(data) = data else {
        return;
    };
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(layout::WINDOW);
    let mut frame = ScreenFrame::new(plane, interactive, events, trace);
    let (x, y, w, h) = layout::WINDOW;
    let rect = frame.rect(x, y, w, h);
    egui::Area::new("xlqy.screen.player-log".into())
        .order(egui::Order::Foreground)
        .interactable(false)
        .fixed_pos(rect.min)
        .show(context, |ui| {
            ui.set_min_size(rect.size());
            view::draw(ui, &mut frame, assets, data);
        });
}
