mod cooling;
#[cfg(test)]
mod cooling_tests;
pub(crate) mod hint;
mod level;
#[cfg(test)]
mod level_tests;
#[cfg(test)]
mod snapshot_tests;
mod view;
#[cfg(test)]
pub(in crate::screen_ui) use view::WINDOW;

use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, root::SourcePlane};

/// Draw the 法术技能 window (KmMySkill::Draw). `now` is the local timeline
/// clock that drives the 间隔进度 cooling sweep and upgrade flash.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    assets: &ScreenAssets,
    data: &crate::ui::SkillPanelView,
    now: f64,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    let window = crate::ui::WindowId::Skill;
    // 界面缩放: the window places itself (design doc decision 37).
    let plane = plane.place_window(view::WINDOW);
    let mut frame = ScreenFrame::new(plane, interactive_rects, events, trace);
    let window_rect = plane.rect(
        view::WINDOW.0,
        view::WINDOW.1,
        view::WINDOW.2,
        view::WINDOW.3,
    );
    egui::Area::new(format!("xlqy.screen.skills.{window:?}").into())
        .order(egui::Order::Foreground)
        // Match the original window's real bounds. A full-plane foreground
        // layer wins egui hit testing even when its background is transparent,
        // which made the visible HUD quick bar unclickable while this window
        // was open.
        .interactable(false)
        .fixed_pos(window_rect.min)
        .show(context, |ui| {
            ui.set_min_size(window_rect.size());
            ui.set_max_size(window_rect.size());
            view::draw(ui, &mut frame, assets, window, data, now);
        });
}
