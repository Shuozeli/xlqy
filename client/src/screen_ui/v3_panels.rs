//! XLQY 3.0 "visionOS Dark Glass Lite" modal sheets — opened from their
//! native game entry points (Combat Power badge -> Map Guide, Character ->
//! Titles, LifeSkill -> Alchemy Workshop, Activity Hub -> Sky Board / Tower /
//! Gacha, Bag item use -> Secret Realm / Gacha, Bag -> Composable Equip Filter).

use bevy_egui::egui::{self, Align2, Color32, Pos2, Stroke};
use xlqy_core::v3_ui::{
    click_chat_coord, format_money_zh, format_remaining_duration_zh,
    GachaWheelUiView, SkyBoardUiView, UiChatCoordClickResult, UiEquipFilterRule,
    V3ActionRequest, V3ItemCategory, V3LiveState,
};
#[cfg(test)]
use xlqy_core::v3_ui::{SecretRealmOptionView, TowerRankRowUiView};
use xlqy_core::UiEvent;
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};
use crate::screen_ui::root::SourcePlane;

mod front;
mod sky_board;
mod state;
mod tower;
mod widgets;
use sky_board::{draw_secret_realm, draw_sky_board};
pub use state::{V3HudState, WorkshopTarget};
use tower::draw_tower_ranking;
pub(crate) use widgets::{glass_pill_button, modal_close_button, money_color, money_label_text, paint_modal_header, tier_style};

/// Draw open XLQY 3.0 glass sheets & clickable chat coordinate chips.
/// Right-side floating shortcut box is retired: every feature opens from its
/// native HUD / window home (bottom HUD 藏珍阁, top-left CP emblem, Character
/// 称号, LifeSkill 工坊, ActivityHub 灵气/通天榜/万兽坛, Bag 秘境卷轴/天兽令).
pub fn draw_v3_hud_overlay(
    ctx: &egui::Context,
    plane: SourcePlane,
    world: &xlqy_core::WorldSnapshot,
    state: &mut V3HudState,
    interactive_rects: &mut Vec<egui::Rect>,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    if !state.status_requested || std::mem::take(&mut state.needs_status_refresh) {
        state.status_requested = true;
        events.push(UiEvent::V3Action(V3ActionRequest::Status));
    }

    let live = crate::runtime::inbox::v3::latest();
    let now_secs = ctx.input(|i| i.time);
    if let Some(st) = live.as_ref() {
        if st.state_seq != 0 && st.state_seq != state.last_handled_state_seq {
            state.last_handled_state_seq = st.state_seq;
            state.sync_timed_realm(
                &st.active_timed_realm_map,
                st.active_timed_realm_remaining_secs,
                now_secs,
            );
            if st.open_sheet == 1 {
                state.secret_realm_open = true;
            } else if st.open_sheet == 2 {
                state.gacha_open = true;
            }
            if !state.filter_synced {
                state.filter_rule_draft = st.filter_rule.clone();
                state.filter_synced = true;
            }
        }
    }
    if state.equip_filter_open {
        crate::screen_ui::inventory::filter_modal::draw(
            ctx,
            plane,
            world,
            state,
            interactive_rects,
            events,
            trace,
        );
    }
    let money = world.char.gold.max(0) as u64;
    let current_map = world.char.map.as_str();

    let server_msg = live
        .as_ref()
        .filter(|s| !s.message.is_empty())
        .map(|s| (s.ok, s.message.clone()));

    let live_ref = live.as_ref();
    if state.sky_board_open {
        draw_sky_board(
            ctx, plane, live_ref, current_map, state, interactive_rects, events, trace,
        );
    }
    if state.secret_realm_open {
        draw_secret_realm(
            ctx,
            plane,
            live_ref,
            current_map,
            money,
            server_msg.as_ref(),
            state,
            interactive_rects,
            events,
            trace,
        );
    }

    // 4. Scheme A 「天兽令 · 万兽仙坛」 16-Slot Ring + Rotating Bagua Altar + Ten-Pull Flip Stage
    if state.gacha_open {
        let gacha_view = live
            .as_ref()
            .and_then(|s| s.gacha.clone())
            .unwrap_or_else(|| GachaWheelUiView {
                token_count: 0,
                mythic_pity: 0,
                mythic_hard_pity: 120,
                rare_pity: 0,
                rare_hard_pity: 25,
                last_reward: None,
                pull_seq: 0,
                last_batch: Vec::new(),
            });
        let now = ctx.input(|i| i.time);
        let fb = server_msg.as_ref().map(|(ok, m)| (*ok, m.as_str()));
        crate::screen_ui::gacha_wheel::draw(
            ctx,
            plane,
            world,
            &gacha_view,
            fb,
            &mut state.gacha_wheel,
            &mut state.gacha_open,
            now,
            interactive_rects,
            events,
            trace,
        );
        if std::mem::take(&mut state.gacha_wheel.open_titles_requested) {
            state.open_altar_tab(1);
        }
        if std::mem::take(&mut state.gacha_wheel.open_wardrobe_requested) {
            state.open_altar_tab(2);
        }
    }

    if state.tower_ranking_open {
        draw_tower_ranking(
            ctx, plane, live_ref, server_msg.as_ref(), state, interactive_rects, events, trace,
        );
    }

    // 5b. Redesigned 「称号图鉴 · 仙尊称号殿」 with 60fps Live VFX Preview Stage
    if state.titles_open {
        let now = ctx.input(|i| i.time);
        let mut vfx_runtime = std::mem::take(&mut state.title_vfx);
        crate::screen_ui::titles_ui::draw_titles_sheet(
            ctx,
            plane,
            world,
            state,
            &mut vfx_runtime,
            live.as_ref(),
            server_msg.as_ref(),
            now,
            interactive_rects,
            events,
            trace,
        );
        state.title_vfx = vfx_runtime;
    }

    // 5b2. 「仙坛灵宝 · 外观衣橱」
    if state.wardrobe_open {
        let now = ctx.input(|i| i.time);
        crate::screen_ui::wardrobe_ui::draw_wardrobe_sheet(
            ctx,
            plane,
            world,
            state,
            live.as_ref(),
            server_msg.as_ref(),
            now,
            interactive_rects,
            events,
            trace,
        );
    } else {
        state.wardrobe_draft.on_close();
        state.wardrobe_last_preview_uri = None;
        state.wardrobe_hovered_pet = None;
    }

    // 5c. Unified 「神兵丹器工坊」 (Equip Enhance/Inlay/Enchant/Upgrade + Multi-Pet/Mount + Alchemy + Filter + Repair)
    if state.alchemy_open {
        let now = ctx.input(|i| i.time);
        let fb = server_msg.as_ref().map(|(ok, m)| (*ok, m.as_str()));
        crate::screen_ui::alchemy_filter::draw_with_world(
            ctx,
            plane,
            Some(world),
            live.as_ref(),
            money,
            fb,
            now,
            state,
            interactive_rects,
            events,
            trace,
        );
    } else {
        // The run is only drawn and moved on in the workshop: without this it
        // would freeze here and go on when the workshop opens again.
        state.forge.stop();
    }

    // 5d. 「战力评分 · 华中地图强度推荐」
    if state.map_guide_open {
        let fb = server_msg.as_ref().map(|(ok, m)| (*ok, m.as_str()));
        crate::screen_ui::map_guide::draw(
            ctx,
            plane,
            live.as_ref(),
            fb,
            state,
            interactive_rects,
            events,
            trace,
        );
    }
}

#[cfg(test)]
mod snapshot_tests;
