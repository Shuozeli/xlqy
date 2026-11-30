//! 系统设置: the redesigned settings sheet over the typed `SystemView`.

mod view;

#[cfg(test)]
mod tests;

use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};

#[cfg(test)]
pub(crate) use view::WINDOW;

pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    data: &crate::ui::SystemView,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    // 界面缩放: the sheet places itself, so the setting previews at once.
    let plane = plane.place_window(view::WINDOW);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    egui::Area::new("xlqy.screen.system".into())
        .order(egui::Order::Foreground)
        .fixed_pos(plane.origin)
        .show(context, |ui| {
            ui.set_min_size(plane.rect.size());
            view::draw(ui, &mut frame, data);
        });
}
