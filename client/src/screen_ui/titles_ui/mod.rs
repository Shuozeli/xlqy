//! Redesigned XLQY 3.0 「称号图鉴 · 仙尊称号殿」 panel.
//!
//! Coordinates the 60fps Live VFX Preview Stage (`stage.rs`), connected
//! collection milestone spine, and 2×3 selectable title cards (`cards.rs`).

mod card;
mod cards;
mod stage;
#[cfg(test)]
mod tests;

use bevy_egui::egui::{self, Rect};
use xlqy_core::v3_ui::UiTitleEntry;
use xlqy_core::world::WorldSnapshot;
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::root::SourcePlane;
use crate::screen_ui::title_vfx::{TitleBurst, TitleVfxRuntime};
use crate::screen_ui::v3_panels::{paint_modal_header, V3HudState};

/// Centered inside the 800×600 source plane, clear of top/bottom HUD bars.
pub const WINDOW: SourceRect = (74.0, 26.0, 652.0, 496.0);
pub(super) const PARENT: &str = "window.V3Titles";

#[allow(clippy::too_many_arguments)]
pub fn draw_titles_sheet(
    ctx: &egui::Context,
    plane: SourcePlane,
    world: &WorldSnapshot,
    state: &mut V3HudState,
    vfx_runtime: &mut TitleVfxRuntime,
    live: Option<&xlqy_core::v3_ui::V3LiveState>,
    server_msg: Option<&(bool, String)>,
    now: f64,
    interactive_rects: &mut Vec<Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    // Keep animating the 60fps preview stage while the gallery is open.
    ctx.request_repaint();

    let wp = plane.place_window(WINDOW);
    let rect = wp.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3);

    let all_titles = live.map(|s| s.titles.clone()).unwrap_or_default();
    let milestones = live.map(|s| s.title_milestones.clone()).unwrap_or_default();
    let owned_count = live.map(|s| s.title_owned_count as usize).unwrap_or(0);
    let equipped_id = live.map(|s| s.equipped_title_id.clone()).unwrap_or_default();
    let equipped_name = live
        .map(|s| s.equipped_title_name.clone())
        .unwrap_or_else(|| world.char.active_title.clone());
    let equipped_tier = live
        .map(|s| s.equipped_title_tier)
        .unwrap_or(world.char.active_title_tier);
    let total_bonus_summary = live
        .map(|s| s.title_total_bonus_summary.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| xlqy_core::tr!("暂无加成").to_string());

    let selected_entry: Option<UiTitleEntry> = state
        .selected_title_id
        .as_deref()
        .and_then(|id| all_titles.iter().find(|t| t.id == id))
        .or_else(|| {
            (!equipped_id.is_empty())
                .then(|| all_titles.iter().find(|t| t.id == equipped_id))
                .flatten()
        })
        .or_else(|| all_titles.iter().find(|t| t.equipped))
        .or_else(|| all_titles.iter().find(|t| t.owned))
        .or_else(|| all_titles.first())
        .cloned();

    egui::Area::new(egui::Id::new("xlqy.v3.sheet.titles"))
        .order(egui::Order::Foreground)
        .fade_in(false)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            ui.set_min_size(rect.size());
            let mut frame = ScreenFrame::new(wp, interactive_rects, events, trace);
            let _ = frame.interact(ui, PARENT, rect);
            frame.record(PARENT, "ui.screen-tree", UiNodeKind::Window, WINDOW, Vec::new(), None);
            glass::paint_sheet(ui, &frame, WINDOW);
            paint_modal_header(
                ui,
                &mut frame,
                PARENT,
                WINDOW,
                xlqy_core::tr!("仙坛灵宝 · 称号殿"),
                xlqy_core::tr!("收集激活被动加成 · 佩戴切换头顶特效"),
                theme::IOS_TEAL,
                theme::IOS_ORANGE,
                "v3.titles.close",
                &mut state.titles_open,
                Some(xlqy_core::guide_links::GuideTopic::Titles),
            );
            if crate::screen_ui::v3_panels::glass_pill_button(
                ui,
                &mut frame,
                PARENT,
                "v3.altar.switch.gacha",
                (WINDOW.0 + WINDOW.2 - 190.0, WINDOW.1 + 14.0, 72.0, 22.0),
                xlqy_core::tr!("万兽仙坛"),
                false,
                true,
            ) {
                state.open_altar_tab(0);
            }
            if crate::screen_ui::v3_panels::glass_pill_button(
                ui,
                &mut frame,
                PARENT,
                "v3.titles.switch.wardrobe",
                (WINDOW.0 + WINDOW.2 - 114.0, WINDOW.1 + 14.0, 72.0, 22.0),
                xlqy_core::tr!("外观衣橱"),
                false,
                true,
            ) {
                state.open_altar_tab(2);
            }

            stage::draw_live_stage(
                ui,
                &mut frame,
                selected_entry.as_ref(),
                &equipped_name,
                equipped_tier,
                vfx_runtime,
                now,
            );
            stage::draw_passive_vault(
                ui,
                &mut frame,
                &equipped_name,
                equipped_tier,
                owned_count,
                all_titles.len(),
                &total_bonus_summary,
            );
            cards::draw_milestones(ui, &mut frame, &milestones, owned_count);
            cards::draw_filter_and_cards(
                ui,
                &mut frame,
                state,
                vfx_runtime,
                &all_titles,
                selected_entry.as_ref().map(|t| t.id.as_str()),
                server_msg,
                now,
            );
        });

    if vfx_runtime
        .stage_burst
        .as_ref()
        .is_some_and(|b| now - b.started_at >= TitleBurst::DURATION)
    {
        vfx_runtime.stage_burst = None;
    }
}
