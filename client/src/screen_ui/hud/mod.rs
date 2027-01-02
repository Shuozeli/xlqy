pub(crate) mod action_buttons;
pub(crate) mod activity_shortcuts;
pub(crate) mod assets;
mod bottom;
pub(crate) mod cast;
pub(crate) mod chat;
mod chat_button;
pub(crate) mod cooldown_clock;
pub(crate) mod daily_tracker;
pub(crate) mod fireworks;
pub(crate) mod location;
pub(crate) mod mailbox_button;
pub(crate) mod minimap;
pub mod model;
pub(crate) mod player_menu;

/// Source origin of the 800x65 bottom status panel (Status.cpp). Shared by
/// the renderer and the structured HUD contract.
pub(crate) const BOTTOM_Y: f32 = 535.0;
pub(crate) mod popups;
mod quick_hint;
mod quick_items;
mod server_label;
pub(crate) mod status;
mod team_list;
mod timed_realm_badge;
mod tooltip;
mod top;

#[cfg(test)]
mod assistant_button;
#[cfg(test)]
mod control_text_tests;
#[cfg(test)]
mod quick_hint_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_tests;
#[cfg(test)]
mod ui_scale_tests;

use bevy_egui::egui;
use xlqy_testkit::UiRenderTree;

use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use crate::MapGrid;

/// The player's own clock.
pub(crate) fn local_time() -> server_label::LocalClock {
    server_label::local_time::now()
}

pub type HudFrame<'a> = ScreenFrame<'a>;

pub(crate) fn is_fullscreen_popup(model: &crate::ui::UiModel) -> bool {
    matches!(model.hud_popup, Some(crate::ui::HudPopup::WorldMap))
        || matches!(model.hud_popup, Some(crate::ui::HudPopup::Help) if model.help_index < 3)
}

#[allow(clippy::too_many_arguments)]
#[cfg(test)]
pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    world: &crate::ui::WorldSnapshot,
    model: &crate::ui::UiModel,
    preparation: &crate::preparation_lifecycle::CastPreparation,
    now: f64,
    grid: &MapGrid,
    location: &location::HudLocation,
    control: &xlqy_core::ControlClock,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    draw_with_v3(
        context,
        plane,
        world,
        model,
        preparation,
        now,
        grid,
        location,
        control,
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
    world: &crate::ui::WorldSnapshot,
    model: &crate::ui::UiModel,
    preparation: &crate::preparation_lifecycle::CastPreparation,
    now: f64,
    grid: &MapGrid,
    location: &location::HudLocation,
    control: &xlqy_core::ControlClock,
    mut v3_hud: Option<&mut crate::screen_ui::v3_panels::V3HudState>,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut UiRenderTree,
) {
    // 界面缩放 (design doc decision 37): each HUD part keeps the edge it is
    // anchored to; the two 800-wide bars stay centred on theirs.
    let plane = plane.base();
    let mut frame = HudFrame::new(plane, interactive_rects, events, trace);
    let (top_bar, bottom_bar) = (plane.place_top_bar(), plane.place_bottom_bar());
    let (top_left, top_right) = (plane.place_top_left(), plane.place_top_right());
    egui::Area::new("xlqy.screen.hud".into())
        .order(egui::Order::Foreground)
        .interactable(false)
        .fixed_pos(plane.origin)
        .show(context, |ui| {
            ui.set_min_size(plane.rect.size());
            frame.with_plane(top_bar, |frame| {
                top::draw(
                    ui,
                    frame,
                    &model::TopHudProjection::from_world_with_target(
                        world,
                        location,
                        control,
                        model.locked_target_id.as_deref(),
                    ),
                    &grid.npc_placements,
                )
            });
            frame.with_plane(bottom_bar, |frame| {
                bottom::draw(
                    ui,
                    frame,
                    world,
                    model,
                    &model::BottomHudProjection::from_world(world),
                    preparation,
                    now,
                )
            });
            frame.with_plane(top_left, |frame| status::draw(ui, frame, world, now));
            let minimap_visible =
                model.system_options[crate::ui::SystemOption::MinimapVisible.index()];
            frame.with_plane(top_right, |frame| {
                let mut minimap_height = None;
                if minimap_visible {
                    minimap_height = minimap::draw(
                        ui,
                        context,
                        frame,
                        world,
                        grid,
                        location,
                        model.system_options[crate::ui::SystemOption::MinimapNpcs.index()],
                        model.system_options[crate::ui::SystemOption::MinimapCoordinates.index()],
                        model.minimap_state,
                        model.minimap_pan,
                        now,
                    );
                }
                if !is_fullscreen_popup(model) {
                    let badges = xlqy_core::activity_hub::badges(model, world);
                    let shortcuts_left =
                        activity_shortcuts::anchor_left(activity_shortcuts::minimap_width(
                            minimap_visible,
                            minimap_height,
                            model.minimap_state,
                        ));
                    let shortcut_rows = if let Some(v3) = v3_hud.as_deref_mut() {
                        activity_shortcuts::draw_v3_four_capsules(
                            ui,
                            frame,
                            shortcuts_left,
                            &badges,
                            v3,
                            now,
                        );
                        4
                    } else {
                        activity_shortcuts::draw(ui, frame, shortcuts_left, &badges, now);
                        xlqy_core::activity_shortcuts::ActivityShortcut::ALL.len()
                    };
                    let mailbox = xlqy_core::mailbox_window::hud_button(model);
                    mailbox_button::draw_below(
                        ui,
                        frame,
                        shortcuts_left,
                        shortcut_rows,
                        &mailbox,
                        now,
                    );
                    let mut below_minimap_top =
                        team_list::top(minimap_visible, minimap_height, model.minimap_state);
                    if let Some(v3) = v3_hud.as_deref_mut() {
                        below_minimap_top += timed_realm_badge::draw(
                            ui,
                            frame,
                            &world.char.map,
                            below_minimap_top,
                            now,
                            v3,
                        );
                    }
                    team_list::draw(ui, frame, world, below_minimap_top);
                    if world.team.members.is_empty() {
                        let tracker = xlqy_core::activity_hub::project_tracker(model, world);
                        let tracker_top = daily_tracker::top(
                            minimap_visible,
                            minimap_height,
                            model.minimap_state,
                        )
                        .max(below_minimap_top);
                        daily_tracker::draw(
                            ui,
                            frame,
                            tracker_top,
                            &tracker,
                            now,
                        );
                    }
                }
            });
            player_menu::draw(ui, &mut frame, world, model);
            popups::draw(ui, &mut frame, model, world);
        });
    frame.with_plane(bottom_bar, |frame| chat::draw_inputs(context, frame, model));
    frame.with_plane(plane.place_window(chat::MODAL_RECT), |frame| {
        chat::draw_modal_overlay(context, frame, model)
    });
    frame
        .trace
        .nodes
        .sort_by(|left, right| left.id.cmp(&right.id));
}
