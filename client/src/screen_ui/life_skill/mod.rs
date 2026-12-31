pub mod auto_enhance_frame;
pub mod auto_enhance_panel;
mod effect;
mod view;
pub(crate) use view::effect_key;
mod widgets;
pub mod window;

use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, root::SourcePlane};

const WINDOW: (f32, f32, f32, f32) = (0.0, 18.0, 309.0, 376.0);

#[allow(clippy::too_many_arguments)]
#[cfg(test)]
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &ScreenAssets,
    world: &crate::ui::WorldSnapshot,
    data: &crate::ui::LifeSkillView,
    effect: Option<(&'static str, f64)>,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    draw_with_v3(
        context,
        plane,
        assets,
        world,
        data,
        effect,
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
    assets: &ScreenAssets,
    world: &crate::ui::WorldSnapshot,
    data: &crate::ui::LifeSkillView,
    effect: Option<(&'static str, f64)>,
    mut v3_hud: Option<&mut crate::screen_ui::v3_panels::V3HudState>,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(WINDOW);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let window_rect = plane.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3);
    egui::Area::new("xlqy.screen.life-skill".into())
        .order(egui::Order::Foreground)
        .interactable(false)
        .fixed_pos(window_rect.min)
        .show(context, |ui| {
            ui.set_min_size(window_rect.size());
            ui.set_max_size(window_rect.size());
            view::draw(ui, &mut frame, assets, world, data, effect, v3_hud.as_deref_mut());
        });
}
