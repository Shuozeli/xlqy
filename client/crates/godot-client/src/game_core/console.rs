//! Commands of the E2E tests.

use super::GameCore;
use crate::{
    entity_interaction_mod::world_entity_interaction,
    movement_sync::{self, interact_or_request_approach, request_walk_path},
    net,
    preparation_lifecycle::ActiveCastPreparation,
    runtime::{self, inbox::*},
};

impl GameCore {
    pub(super) fn drain_console_commands(&mut self, now_ms: u64) {
        let cmds: Vec<String> = CMDS.lock().unwrap().drain(..).collect();
        if cmds.is_empty() {
            return;
        }
        let world = FBS_WORLD.lock().unwrap().clone().unwrap_or_default();
        for raw in cmds {
            let c = raw.trim();
            if c.is_empty() {
                continue;
            }
            let parts: Vec<&str> = c.split_whitespace().collect();
            match parts.as_slice() {
                ["walk", x, y] => {
                    if let (Ok(x), Ok(y)) = (x.parse::<f32>(), y.parse::<f32>()) {
                        self.walker.pending = None;
                        self.walker.pending_target = None;
                        request_walk_path(&mut self.walker, glam::Vec2::new(x, y));
                    }
                }
                ["portal", pid] => net::send_use_portal(pid),
                ["click", name] => {
                    if let Some(ent) = world.entities.iter().find(|e| e.name == *name) {
                        if let Some(act) = world_entity_interaction(&world, ent) {
                            interact_or_request_approach(
                                &mut self.walker,
                                &mut self.actions,
                                act,
                                &ent.id,
                                glam::Vec2::new(ent.x as f32, ent.y as f32),
                            );
                        }
                    }
                }
                ["clickid", id] => {
                    if let Some(ent) = world.entities.iter().find(|e| e.id == *id) {
                        if let Some(act) = world_entity_interaction(&world, ent) {
                            interact_or_request_approach(
                                &mut self.walker,
                                &mut self.actions,
                                act,
                                &ent.id,
                                glam::Vec2::new(ent.x as f32, ent.y as f32),
                            );
                        }
                    }
                }
                ["attacknow", id] => {
                    if self.walker.run_active {
                        let (x, y, dir) = movement_sync::stand_in_place(&mut self.walker);
                        net::send_bytes(&xlqy_wire::encode_stand(x, y, dir, 0, ""));
                    }
                    self.actions.push("attack", id, 0);
                }
                ["talk", id] => {
                    if let Some(ent) = world
                        .entities
                        .iter()
                        .find(|e| e.id == *id && e.kind == "npc")
                    {
                        self.walker.pending = Some(("talk".into(), ent.id.clone(), 0));
                        let target = glam::Vec2::new(ent.x as f32, ent.y as f32);
                        self.walker.pending_target = Some(target);
                        request_walk_path(&mut self.walker, target);
                    } else {
                        self.actions.push("talk", id, 0);
                    }
                }
                ["autoplay"] => {
                    let running = ASSISTANT_SERVER_VIEW.lock().unwrap().shown_running();
                    runtime::inbox::press_assistant(!running);
                }
                ["assistantconfigstale"] => {
                    let mut view = ASSISTANT_SERVER_VIEW.lock().unwrap();
                    view.config_editor
                        .set_activity_enabled(crate::assistant::ACTIVITY_MINE, true);
                    let request_id =
                        ASSISTANT_CLIENT_REQUEST_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if view.config_editor.begin_save(request_id).is_ok() {
                        net::send_bytes(&xlqy_wire::encode_assistant_config(
                            request_id,
                            0,
                            view.runtime_revision,
                            view.config_editor.base_revision.saturating_sub(1),
                            view.config_editor.config_version.max(1),
                            &view.config_editor.draft,
                        ));
                    }
                }
                ["assistantlegacyfilter"] => {
                    let mut view = ASSISTANT_SERVER_VIEW.lock().unwrap();
                    if let Some(act) = view.config_editor.draft.activities.get_mut(4) {
                        act.filter.exclude_exact_names = vec!["旧怪物".into()];
                    }
                }
                ["preparecast", dur_s, skill_id] => {
                    if let Ok(dur) = dur_s.parse::<u32>() {
                        self.preparation.active = Some(ActiveCastPreparation {
                            cast_id: "debug-cast".into(),
                            skill_id: (*skill_id).into(),
                            skill_name: (*skill_id).into(),
                            actor_action: "法术".into(),
                            started_at_ms: now_ms,
                            duration_ms: dur,
                        });
                    }
                }
                ["clearpreparecast"] => {
                    self.preparation.active = None;
                }
                ["setupbaractors"] => {
                    net::send_bytes(&xlqy_wire::encode_debug_actor_bars("", false, false));
                }
                ["previewactor", template_id] => {
                    net::send_bytes(&xlqy_wire::encode_debug_actor_bars(
                        template_id,
                        false,
                        false,
                    ));
                }
                ["previewpetcombat", template_id] => {
                    net::send_bytes(&xlqy_wire::encode_debug_actor_bars(
                        template_id,
                        true,
                        false,
                    ));
                }
                ["previewreward", template_id] => {
                    net::send_bytes(&xlqy_wire::encode_debug_actor_bars(
                        template_id,
                        false,
                        true,
                    ));
                }
                ["engageexistingactor", actor_id, x_s, y_s] => {
                    if let (Ok(x), Ok(y)) = (x_s.parse::<u16>(), y_s.parse::<u16>()) {
                        net::send_bytes(&xlqy_wire::encode_debug_engage_existing_actor(
                            actor_id, x, y,
                        ));
                    }
                }
                ["talknow", id] => {
                    if self
                        .walker
                        .pending
                        .as_ref()
                        .is_some_and(|(a, tid, _)| a == "talk" && tid == *id)
                    {
                        self.walker.pending = None;
                        self.walker.pending_target = None;
                        self.walker.target = None;
                        self.walker.waypoints.clear();
                        self.walker.route_destination = None;
                        self.walker.path_waiting = false;
                    }
                    self.actions.push("talk", id, 0);
                }
                ["cleartalkpending", id] => {
                    if self
                        .walker
                        .pending
                        .as_ref()
                        .is_some_and(|(a, tid, _)| a == "talk" && tid == *id)
                    {
                        self.walker.pending = None;
                        self.walker.pending_target = None;
                        self.walker.target = None;
                        self.walker.waypoints.clear();
                        self.walker.route_destination = None;
                        self.walker.path_waiting = false;
                    }
                }
                [verb] => self.actions.push(verb, "", 0),
                [verb, arg] => self.actions.push(verb, arg, 0),
                [verb, arg, idx_s] => {
                    let idx = idx_s.parse::<u64>().unwrap_or(0);
                    self.actions.push(verb, arg, idx);
                }
                _ => {}
            }
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }
    }
}
