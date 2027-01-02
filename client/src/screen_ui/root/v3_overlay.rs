//! V3 combat-power emblem, body-transform revert button, and V3 HUD overlays
//! painted above the dock window stack in [`super::screen_frame`].

use bevy_egui::egui;

use super::{ScreenUiRuntime, SourcePlane};

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_v3_overlays(
    context: &egui::Context,
    source_plane: SourcePlane,
    view: &crate::ui::ViewState,
    world: &crate::ui::WorldSnapshot,
    model: &crate::ui::UiModel,
    now_seconds: f64,
    runtime: &mut ScreenUiRuntime,
    events: &mut Vec<crate::ui::UiEvent>,
    trace: &mut xlqy_testkit::UiRenderTree,
) {
    let v3_live = crate::runtime::inbox::v3::latest();
    if let Some(live) = v3_live.as_ref() {
        if let Some(cp) = live.combat_power.as_ref() {
            runtime.v3_hud.cp_surge.observe(
                cp,
                &live.map_recommendations,
                now_seconds,
            );
        }
    }
    if !super::super::hud::is_fullscreen_popup(model) {
        let left_occluded = view.windows_open.iter().any(|w| {
            matches!(
                w,
                crate::ui::WindowId::Shop
                    | crate::ui::WindowId::Storage
                    | crate::ui::WindowId::Character
                    | crate::ui::WindowId::VendingSeller
                    | crate::ui::WindowId::VendingBuyer
                    | crate::ui::WindowId::Trade
                    | crate::ui::WindowId::Skill
                    | crate::ui::WindowId::Task
            )
        });
        let v3_modal_open = runtime.v3_hud.any_modal_open();
        if !left_occluded && !v3_modal_open {
            if v3_live.is_some() {
                super::super::cp_hud::draw_emblem(
                    context,
                    source_plane,
                    v3_live.as_ref(),
                    &mut runtime.v3_hud,
                    now_seconds,
                    &mut runtime.interactive_rects,
                    trace,
                );
            }
            if world.char.body_transformed {
                super::super::cp_hud::draw_revert_body_button(
                    context,
                    source_plane,
                    &mut runtime.interactive_rects,
                    events,
                    trace,
                );
            }
        }
        super::super::v3_panels::draw_v3_hud_overlay(
            context,
            source_plane,
            world,
            &mut runtime.v3_hud,
            &mut runtime.interactive_rects,
            events,
            trace,
        );
        super::super::cp_hud::draw_surge_banner(
            context,
            source_plane,
            &mut runtime.v3_hud.cp_surge,
            now_seconds,
            trace,
        );
    }
    runtime.v3_hud.raise_front(context, &view.windows_open);
}
