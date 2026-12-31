//! What the player did on the screens.

use std::sync::atomic::Ordering;

use super::GameCore;
use crate::{
    assistant, assistant_window,
    bridge_queue::ACTIVE_SHEET,
    corpse_peeling, mobile_bridge, ranking_inbox,
    runtime::{self, inbox::*},
    shop_windows, social_commands, ui,
    ui_event::{apply_ui_event, EMPTY_WORLD},
};

impl GameCore {
    pub(crate) fn step_ui_state(&mut self, direct_events: Vec<ui::UiEvent>, now_ms: u64) {
        self.model.clock_ms = now_ms;
        let (authoritative_cursor, enhance_prompt, craft_prompt) = {
            let mut guard = FBS_WORLD.lock().unwrap();
            let enhance_prompt = guard.as_mut().and_then(|w| w.enhance_prompt.take());
            let craft_prompt = guard.as_mut().and_then(|w| w.craft_prompt.take());
            if enhance_prompt.is_some() || craft_prompt.is_some() {
                FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
            }
            // The guide's lines go to the system log, not into a window.
            if self.model.chat_notice.is_some() {
                if let Some(world) = guard.as_mut() {
                    xlqy_core::action_feedback::log_chat_notice(&mut self.model, world);
                    FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
                }
            }
            let world = guard.as_ref().unwrap_or(&EMPTY_WORLD);
            let assistant_open = self.model.is_open(ui::WindowId::Assistant);
            // It copies every NPC of the map, so not on each frame.
            let observed = (
                world.char.map.clone(),
                self.grid.loaded_for.clone(),
                self.grid.npc_placements.len(),
                assistant_open,
            );
            if self.observed_map.as_ref() != Some(&observed) {
                xlqy_core::assistant::tasks::observe_map(
                    &mut self.model.assistant.tasks,
                    &world.char.map,
                    &self.grid.loaded_for,
                    &self.grid.npc_placements,
                    assistant_open,
                );
                self.observed_map = Some(observed);
            }
            self.model.pk.sync(world);
            // Immediately drop target lock & pending melee chase when the target dies,
            // despawns, or leaves the 440x340 combat lock window!
            if let Some(locked_id) = self.model.locked_target_id.as_deref() {
                let hx = if self.walker.have_pos {
                    self.walker.pos.x
                } else {
                    world.char.x as f32
                };
                let hy = if self.walker.have_pos {
                    self.walker.pos.y
                } else {
                    world.char.y as f32
                };
                let keep_lock = world
                    .entities
                    .iter()
                    .find(|e| e.id == locked_id)
                    .is_some_and(|e| {
                        e.state != 8
                            && e.kind != "corpse"
                            && !corpse_peeling::is_dead_enemy(e)
                            && (e.x as f32 - hx).abs() <= 440.0
                            && (e.y as f32 - hy).abs() <= 340.0
                    });
                if !keep_lock {
                    if self
                        .walker
                        .pending
                        .as_ref()
                        .is_some_and(|(act, tid, _)| act == "attack" && tid == locked_id)
                    {
                        self.walker.pending = None;
                        self.walker.pending_target = None;
                    }
                    self.model.locked_target_id = None;
                    self.ui_rev = self.ui_rev.wrapping_add(1);
                }
            }
            let trade_active = !world.trade.partner.is_empty();
            if trade_active && !self.trade_was_active {
                let _ = ui::reduce(
                    &mut self.model,
                    ui::UiEvent::OpenWindow(ui::WindowId::Trade),
                );
                self.ui_rev = self.ui_rev.wrapping_add(1);
            } else if !trade_active && self.trade_was_active {
                social_commands::trade_ended(&mut self.model);
                self.ui_rev = self.ui_rev.wrapping_add(1);
            }
            self.trade_was_active = trade_active;
            (
                ui::slot_occupant(world, ui::SlotRef::Cursor),
                enhance_prompt,
                craft_prompt,
            )
        };
        if let Some((action, ok, sentence)) = craft_prompt {
            let _ = ui::reduce(
                &mut self.model,
                ui::UiEvent::CraftPrompt {
                    action,
                    ok,
                    sentence,
                },
            );
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }
        if let Some(sentence) = enhance_prompt {
            let _ = ui::reduce(&mut self.model, ui::UiEvent::EnhancePrompt(sentence));
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }

        // Lock order: read ACTIVE_SHEET before FBS_WORLD.
        let sheet = ACTIVE_SHEET.lock().unwrap().clone();
        let craft_shown = sheet == "craft";
        let mut sheet_events = if self.session.in_game_world() {
            let guard = FBS_WORLD.lock().unwrap();
            let world = guard.as_ref().unwrap_or(&EMPTY_WORLD);
            self.craft_sheet
                .step(&self.model, world, craft_shown, now_ms)
        } else {
            self.craft_sheet.reset();
            Vec::new()
        };
        // 仙侣助手 fetches its settings when it opens, as on the desktop. Opened
        // only with the first change, it would throw that change away. 先留着
        // on leaving keeps changes for the next time.
        let assistant_shown = sheet == "assistant" && self.session.in_game_world();
        if assistant_shown && !self.assistant_shown && !mobile_bridge::commands::assistant_dirty() {
            sheet_events.push(ui::UiEvent::CloseWindow(ui::WindowId::Assistant));
            sheet_events.push(ui::UiEvent::OpenWindow(ui::WindowId::Assistant));
        }
        self.assistant_shown = assistant_shown;
        for ev in sheet_events {
            apply_ui_event(&mut self.model, ev, &mut self.actions);
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }

        let cursor_matches = match (&authoritative_cursor, &self.model.carried) {
            (None, None) => true,
            (None, Some(c)) => c.source != ui::SlotRef::Cursor,
            (Some(_), Some(c)) if c.source != ui::SlotRef::Cursor => true,
            (Some(item), Some(c)) => {
                c.source == ui::SlotRef::Cursor
                    && c.item.name == item.name
                    && c.item.qty == item.qty
            }
            (Some(_), None) => false,
        };
        if !cursor_matches {
            let _ = ui::reduce(
                &mut self.model,
                ui::UiEvent::SyncServerCursor(authoritative_cursor),
            );
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }

        for ev in direct_events {
            apply_ui_event(&mut self.model, ev, &mut self.actions);
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }

        if self.model.pk.logout_countdown.is_some() {
            apply_ui_event(
                &mut self.model,
                ui::UiEvent::Pk(xlqy_core::pk_mode::PkUiEvent::LogoutTick),
                &mut self.actions,
            );
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }

        let screen_events: Vec<_> = shop_windows::drain()
            .into_iter()
            .chain(ranking_inbox::drain())
            .chain(runtime::inbox::player_log::drain())
            .chain(runtime::inbox::afk::drain())
            .chain(runtime::inbox::welfare::drain())
            .chain(runtime::inbox::mailbox::drain())
            .chain(runtime::inbox::feedback::drain())
            .chain(assistant_window::drain())
            .chain(runtime::inbox::afk::missing(&self.model))
            .collect();
        if !screen_events.is_empty() {
            for ev in screen_events {
                apply_ui_event(&mut self.model, ev, &mut self.actions);
            }
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }

        let inbox_cmds: Vec<String> = UI_INBOX.lock().unwrap().drain(..).collect();
        for c in inbox_cmds {
            if let Some(cmd) = assistant::ui::parse_semantic_command(c.trim()) {
                assistant::ui::apply_semantic_command(cmd);
                self.ui_rev = self.ui_rev.wrapping_add(1);
                continue;
            }
            let parsed = {
                let w_clone = FBS_WORLD.lock().unwrap().clone();
                ui::parse_event(c.trim(), w_clone.as_ref().unwrap_or(&EMPTY_WORLD))
            };
            if let Some(ev) = parsed {
                apply_ui_event(&mut self.model, ev, &mut self.actions);
                self.ui_rev = self.ui_rev.wrapping_add(1);
            }
        }
    }
}
