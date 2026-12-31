//! The walk, the camera and taps on the world.

use std::sync::atomic::Ordering;

use super::GameCore;
use crate::{
    entity_interaction_mod::{pending_entity_action_valid, world_entity_interaction},
    map_view,
    movement_sync::{self, interact_or_request_approach, request_walk_path},
    runtime::inbox::*,
    ui, world_click, world_scene,
};

impl GameCore {
    pub(super) fn step_walker_and_camera(&mut self, dt: f32, now_ms: u64) {
        if !self.session.in_game_world() {
            return;
        }
        let timers = FBS_WORLD
            .lock()
            .unwrap()
            .as_ref()
            .map(|w| w.control)
            .unwrap_or_default();
        if xlqy_movement::observe_control(&mut self.walker, timers, self.elapsed_sec) {
            if let Some(target) = self.walker.pending_target {
                request_walk_path(&mut self.walker, target);
            }
        }
        xlqy_movement::advance_clock(&mut self.walker, dt);
        if !world_click::step_jump(&mut self.walker, &self.grid, self.elapsed_sec, dt) {
            self.step_run(dt, now_ms);
        }
        self.step_camera(dt);
    }

    pub(super) fn step_run(&mut self, dt: f32, now_ms: u64) {
        if self.walker.pending.is_none() {
            self.walker.pending_unrouted = false;
        }
        {
            let seq = LAST_ACTION_OUTCOME_SEQ.load(Ordering::Relaxed);
            let seen = self.walker.chase_seen_seq.replace(seq);
            if seen.is_some_and(|s| s != seq) {
                let chase = LAST_ACTION_OUTCOME
                    .lock()
                    .unwrap()
                    .clone()
                    .and_then(|outcome| {
                        let world = FBS_WORLD.lock().unwrap();
                        world.as_ref().and_then(|w| {
                            let refused = xlqy_movement::RefusedAction {
                                kind: outcome.kind,
                                result: outcome.result,
                                reason: &outcome.reason,
                                actor_id: &outcome.actor_id,
                                target_id: &outcome.target_id,
                            };
                            xlqy_movement::refused_repeat_target(
                                refused,
                                &self.walker,
                                w,
                                |world, entity| {
                                    world_entity_interaction(world, entity) == Some("attack")
                                },
                            )
                        })
                    });
                if let Some((target_id, target)) = chase {
                    interact_or_request_approach(
                        &mut self.walker,
                        &mut self.actions,
                        "attack",
                        &target_id,
                        target,
                    );
                }
            }
        }
        if let Some((action, argument, _)) = self.walker.pending.as_ref() {
            let valid = FBS_WORLD
                .lock()
                .unwrap()
                .as_ref()
                .is_none_or(|w| pending_entity_action_valid(w, action, argument));
            if !valid {
                self.walker.pending = None;
                self.walker.pending_target = None;
            }
        }
        let frame = xlqy_movement::StepFrame {
            now_ms,
            delta_seconds: dt,
            speed: movement_sync::current_run_speed(),
        };
        let mut out = Vec::new();
        xlqy_movement::walk_step(
            &mut self.walker,
            frame,
            &self.grid,
            &movement_sync::StoreWorld,
            &mut out,
        );
        movement_sync::send(out, |a, arg, idx| self.actions.push(a, arg, idx));

        if self.walker.route_unreachable
            && xlqy_movement::take_route_unreachable(&mut self.walker, now_ms)
        {
            if let Some(world) = FBS_WORLD.lock().unwrap().as_mut() {
                xlqy_core::action_feedback::push_system_line(
                    world,
                    xlqy_core::tr!("无法到达目标位置").to_owned(),
                );
                FBS_WORLD_REVISION.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// A tap on the world, or the place a held key was pointed at.
    pub(crate) fn touch_world(
        &mut self,
        aim: Option<world_click::Aim>,
        at: (f32, f32),
        viewport: (f32, f32),
    ) {
        if !self.session.in_game_world() {
            return;
        }
        // CRITICAL: clone and release `FBS_WORLD` first! Walking and acting
        // lock it again (`movement_sync::run_context()`).
        let Some(world) = FBS_WORLD.lock().unwrap().clone() else {
            return;
        };
        let acted = world_scene::touch(
            aim,
            at,
            viewport,
            &world,
            &mut self.model,
            &mut self.walker,
            &self.grid,
            &self.remote_positions,
            &mut self.actions,
            &self.world_render,
        );
        if acted {
            world_click::stop_guide(&mut self.mobile_runtime.guide, &mut self.model);
        }
        self.ui_rev = self.ui_rev.wrapping_add(1);
    }

    pub(super) fn step_camera(&mut self, dt: f32) {
        // Camera follow & smooth scroll (supports continuous 0.5x–2.0x pinch-to-zoom + settings presets)
        self.save_changed_settings();
        let settings_zoom = self.model.settings.world_zoom.factor();
        if (settings_zoom - self.last_settings_zoom).abs() > 0.001 {
            self.last_settings_zoom = settings_zoom;
            self.pinch_zoom = None;
        }
        let zoom = self.pinch_zoom.unwrap_or(settings_zoom).clamp(0.5, 2.0);
        self.walker.view = movement_sync::WorldView::with_zoom(zoom);
        let (hero_pos, drawn) = if self.walker.have_pos {
            (self.walker.pos, self.walker.display_pos())
        } else {
            let char_pos = FBS_WORLD
                .lock()
                .unwrap()
                .as_ref()
                .map_or(glam::Vec2::ZERO, |w| {
                    glam::Vec2::new(w.char.x as f32, w.char.y as f32)
                });
            (char_pos, char_pos)
        };
        let smooth_scroll = self.model.system_options[ui::SystemOption::SmoothScroll.index()];
        map_view::follow_camera(&mut self.walker, hero_pos, drawn, smooth_scroll, dt);
    }
}
