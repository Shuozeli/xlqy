//! What earlier commands left to do, once each frame in the game.

use std::sync::atomic::Ordering;

use super::{
    assistant::{assistant_conflict, assistant_saving, open_assistant},
    slots::{first_free_bag_slot, push_move_item},
    Context,
};
use crate::ui;

/// Flush a quick-skill queued while running once movement stops.
pub(super) fn run(context: &mut Context) {
    let state = &mut *context.state;
    let world = context.world;
    let model = &mut *context.model;
    let walker = &mut *context.walker;
    let actions = &mut *context.actions;
    let ui_events = &mut *context.ui_events;
    let now_seconds = context.now_seconds;
    if let Some(queued_slot) = state.queued_quick_skill {
        if !walker.moving && !walker.run_active && walker.jump.is_none() {
            state.queued_quick_skill = None;
            ui_events.push(ui::UiEvent::QuickSkill(queued_slot));
        }
    }
    if state.pending_autoplay_after_save || state.pending_run_after_save.is_some() {
        let saving = assistant_saving();
        let conflict = assistant_conflict();
        if !saving {
            if state.pending_autoplay_after_save {
                state.pending_autoplay_after_save = false;
                if !conflict {
                    ui_events.push(ui::UiEvent::Autoplay);
                }
            }
            if let Some(run) = state.pending_run_after_save.take() {
                if !conflict {
                    open_assistant(model);
                    ui_events.push(ui::UiEvent::AssistantWindow(
                        xlqy_core::assistant::window::WindowEvent::Command(
                            xlqy_core::assistant::window::WindowCommand::Run(run),
                        ),
                    ));
                }
            }
        }
    }
    if let Some(stats_act) = state.pending_stats_action {
        let (ready, pending, cur_seq, stale_err) = {
            let av = crate::runtime::inbox::ASSISTANT_SERVER_VIEW.lock().unwrap();
            let stale_err = !av.statistics_feedback.is_empty()
                || (av.last_control_kind != 0 && av.last_control_reason.starts_with("stale-"));
            (
                av.synchronized && av.statistics_ready,
                av.statistics_pending.is_some(),
                av.statistics.sequence,
                stale_err,
            )
        };
        if !pending && ready {
            if state.pending_stats_unsent {
                state.pending_stats_unsent = false;
                state.pending_stats_base_seq = cur_seq;
                ui_events.push(ui::UiEvent::AssistantStatistics(stats_act));
            } else if cur_seq > state.pending_stats_base_seq {
                state.pending_stats_action = None;
                state.pending_stats_retries = 0;
            } else if stale_err && state.pending_stats_retries > 0 {
                state.pending_stats_retries -= 1;
                state.pending_stats_base_seq = cur_seq;
                ui_events.push(ui::UiEvent::AssistantStatistics(stats_act));
            } else {
                state.pending_stats_action = None;
                state.pending_stats_retries = 0;
            }
        }
    } else {
        let now_ms = (now_seconds * 1_000.0).max(0.0) as u64;
        if now_ms.saturating_sub(state.last_auto_stats_refresh_ms) >= 500 {
            let sheet_is_asst = crate::ACTIVE_SHEET
                .lock()
                .ok()
                .is_some_and(|s| s.as_str() == "assistant");
            if sheet_is_asst {
                let can_poll = {
                    let av = crate::runtime::inbox::ASSISTANT_SERVER_VIEW.lock().unwrap();
                    av.synchronized && av.statistics_ready && av.statistics_pending.is_none()
                };
                if can_poll {
                    state.last_auto_stats_refresh_ms = now_ms;
                    ui_events.push(ui::UiEvent::AssistantStatistics(
                        xlqy_core::assistant::statistics::Action::Refresh,
                    ));
                }
            }
        }
    }
    // Touch-first mobile HUD has no floating mouse cursor; automatically stash
    // server-placed cursor items (e.g. crafted medicine, overflow stacks) into Bag.
    if world
        .cursor
        .as_ref()
        .is_some_and(|it| !it.name.is_empty() && it.qty > 0)
    {
        let world_rev = crate::FBS_WORLD_REVISION.load(Ordering::Relaxed);
        let now_ms = (now_seconds * 1_000.0).max(0.0) as u64;
        if world_rev != state.last_cursor_stash_rev
            || now_ms.saturating_sub(state.last_cursor_stash_ms) >= 500
        {
            if let Some(bag_slot) = first_free_bag_slot(world) {
                state.last_cursor_stash_rev = world_rev;
                state.last_cursor_stash_ms = now_ms;
                push_move_item(actions, ui::SlotRef::Cursor, ui::SlotRef::Bag(bag_slot));
            }
        }
    }
}
