//! 系统设置: the redesigned settings sheet over the typed `SystemView`.

mod view;

#[cfg(test)]
mod tests;

use bevy_egui::egui;
use xlqy_core::system_settings::SystemSettingsEvent;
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
    for event in events.iter() {
        if matches!(event, crate::ui::UiEvent::SystemSettings(SystemSettingsEvent::OpenAssetPack)) {
            asset_pack::open_panel();
        }
    }
}

// The page's resource pack panel exists only in the web version.
#[cfg(target_arch = "wasm32")]
use crate::net::asset_pack;
#[cfg(not(target_arch = "wasm32"))]
mod asset_pack {
    pub(super) fn offered() -> bool {
        false
    }
    pub(super) fn open_panel() {}
}
