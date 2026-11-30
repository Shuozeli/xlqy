mod view;

use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, root::SourcePlane};
use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

#[allow(clippy::too_many_arguments)]
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &ScreenAssets,
    world: &crate::ui::WorldSnapshot,
    data: &crate::ui::TradeView,
    interactive: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window((0.0, 18.0, 309.0, 376.0));
    let mut frame = ScreenFrame::new(plane, interactive, events, trace);
    // Trade.cpp owns only the source window at (0, 18, 309, 376).  Keeping
    // this Area at the full 800x600 plane makes its transparent half consume
    // pointer input intended for the inventory shown beside it.
    let window_rect = plane.rect(0.0, 18.0, 309.0, 376.0);
    egui::Area::new("xlqy.screen.trade".into())
        .order(egui::Order::Foreground)
        .fixed_pos(window_rect.min)
        .show(context, |ui| {
            ui.set_min_size(window_rect.size());
            ui.set_max_size(window_rect.size());
            view::draw(ui, &mut frame, assets, world, data);
        });
}
