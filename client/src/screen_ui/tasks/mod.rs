mod detail_text;
pub(crate) mod navigation;
mod npc_link;
mod query;
mod view;
mod widgets;

#[cfg(test)]
mod npc_link_tests;
#[cfg(test)]
mod query_tests;

use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

use xlqy_core::wayfinding::places::Here;

use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, root::SourcePlane};

#[allow(clippy::too_many_arguments)]
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &ScreenAssets,
    window: crate::ui::WindowId,
    task: Option<&crate::ui::TaskView>,
    query: Option<&crate::ui::TaskQueryView>,
    here: Here<'_>,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let bounds = match window {
        crate::ui::WindowId::Task => view::WINDOW,
        crate::ui::WindowId::TaskQuery => view::QUERY_WINDOW,
        _ => return,
    };
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(bounds);
    frame.plane = plane;
    let window_rect = plane.rect(bounds.0, bounds.1, bounds.2, bounds.3);
    egui::Area::new(format!("xlqy.screen.tasks.{window:?}").into())
        .order(egui::Order::Foreground)
        .interactable(false)
        .fixed_pos(window_rect.min)
        .show(context, |ui| {
            ui.set_min_size(window_rect.size());
            ui.set_max_size(window_rect.size());
            view::draw(ui, &mut frame, assets, window, task, query, here);
        });
}
