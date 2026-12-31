//! What came from the server.

use std::sync::{atomic::Ordering, Arc};

use super::GameCore;
use crate::{
    frame_cost, monotonic_elapsed,
    movement_sync::{self, defer_local_run_destination},
    net, path_correlation,
    runtime::inbox::*,
    runtime_guild_capabilities_impl, static_asset_url, ui, world_scene,
};

impl GameCore {
    pub(crate) fn sync_cached_world(&mut self) -> Arc<ui::WorldSnapshot> {
        let rev = FBS_WORLD_REVISION.load(Ordering::Acquire);
        if self.cached_world_rev != rev || rev == 0 {
            let guard = FBS_WORLD.lock().unwrap();
            if let Some(w) = guard.as_ref() {
                self.cached_world = frame_cost::timed("tick.world_copy", || Arc::new(w.clone()));
                self.cached_world_rev = rev.max(1);
            } else {
                self.cached_world = Arc::new(ui::WorldSnapshot::default());
                self.cached_world_rev = 0;
            }
        }
        Arc::clone(&self.cached_world)
    }

    pub(super) fn step_world_inboxes(&mut self, now_ms: u64) {
        for server_time_ms in SERVER_TIME_INBOX.lock().unwrap().drain(..) {
            self.server_timeline.0.observe(server_time_ms, now_ms);
            runtime_guild_capabilities_impl::expire_guild_capabilities_at(Some(server_time_ms));
        }
        path_correlation::expire(monotonic_elapsed());

        let peer_requests = {
            let world_guard = FBS_WORLD.lock().unwrap();
            let events: Vec<_> = MOVEMENT_TRANSPORT_INBOX.lock().unwrap().drain(..).collect();
            if let Some(world) = world_guard.as_ref() {
                let placement_rev = FBS_PLACEMENT_REVISION.load(Ordering::Relaxed);
                if xlqy_movement::apply_placement(&mut self.walker, world, placement_rev) {
                    self.walker.smooth_camera_ready = false;
                }
                let local_actor_id = format!("entity/player/{}", world.char.name);
                self.remote_motions.0.set_map(&world.char.map);
                for jump in REMOTE_JUMP_INBOX.lock().unwrap().drain(..) {
                    if jump.entity_id != local_actor_id {
                        self.remote_motions.0.apply_jump(&jump, now_ms);
                    }
                }
                let mut reqs = Vec::new();
                for ev in events {
                    match ev {
                        MovementTransportEvent::Typed(typed) => {
                            self.apply_typed_motion(world, &local_actor_id, typed, now_ms);
                        }
                        MovementTransportEvent::PeerManual(manual) => {
                            if let Some(r) = movement_sync::peer_manual_path::apply_event(
                                world,
                                &mut self.remote_motions,
                                manual,
                                now_ms,
                            ) {
                                reqs.push(r);
                            }
                        }
                        MovementTransportEvent::LocalRun { destination } => {
                            defer_local_run_destination(&mut self.walker, destination);
                        }
                    }
                }
                reqs.extend(movement_sync::peer_manual_path::apply_frame(
                    world,
                    &mut self.remote_motions,
                    Vec::new(),
                    now_ms,
                ));
                reqs
            } else {
                Vec::new()
            }
        };
        for req in peer_requests {
            net::fetch_remote_path(req);
        }

        for (x, y, accepted) in MOVE_INBOX.lock().unwrap().drain(..) {
            movement_sync::apply_move_result(&mut self.walker, (x, y), accepted);
        }
        if let Some(reply) = PATH_INBOX.lock().unwrap().take() {
            let _ = movement_sync::apply_path_reply(&mut self.walker, &self.grid, &reply);
        }
        if let Some(res) = MAP_INBOX.lock().unwrap().take() {
            self.grid.apply_resource(res, |rel| {
                if rel.is_empty() {
                    String::new()
                } else {
                    static_asset_url(rel)
                }
            });
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }
        world_scene::advance_local_swing(&mut self.walker, self.elapsed_sec);
    }

    pub(super) fn apply_typed_motion(
        &mut self,
        world: &ui::WorldSnapshot,
        local_actor_id: &str,
        event: xlqy_core::ActorMotionEvent,
        now_ms: u64,
    ) {
        match event {
            xlqy_core::ActorMotionEvent::Reset => {
                self.remote_motions.0.reset(&world.char.map);
                self.walker.server_motion = None;
            }
            xlqy_core::ActorMotionEvent::Plan(plan) => {
                if plan.actor_id == local_actor_id {
                    if plan.map_id != self.walker.last_map
                        || self
                            .walker
                            .server_motion
                            .as_ref()
                            .is_some_and(|c| c.movement_id() >= plan.movement_id)
                    {
                        return;
                    }
                    let started = self
                        .server_timeline
                        .0
                        .local_time_for(plan.server_started_at_ms, now_ms);
                    if let Some(track) = xlqy_core::ActorMotionTrack::new(plan, started) {
                        let sample = track.sample(now_ms);
                        self.walker.pos = glam::Vec2::new(sample.position.x, sample.position.y);
                        self.walker.prev_tick_pos = self.walker.pos;
                        self.walker.tick_interpolating = false;
                        self.walker.last_server = self.walker.pos;
                        self.walker.have_pos = true;
                        self.walker.target = None;
                        self.walker.waypoints.clear();
                        self.walker.route_destination = None;
                        self.walker.pending_source_destination = None;
                        self.walker.path_waiting = false;
                        self.walker.run_active = false;
                        self.walker.checkpoint_elapsed = 0.0;
                        self.walker.server_motion = Some(track);
                    }
                } else {
                    let started = self
                        .server_timeline
                        .0
                        .local_time_for(plan.server_started_at_ms, now_ms);
                    self.remote_motions
                        .0
                        .apply_plan_blended(plan, started, now_ms);
                }
            }
            xlqy_core::ActorMotionEvent::Reaffirmed(ev) => {
                if ev.actor_id == local_actor_id {
                    if ev.map_id == self.walker.last_map {
                        if let Some(track) = self.walker.server_motion.as_mut() {
                            track.apply_reaffirm(&ev, now_ms);
                        }
                    }
                } else {
                    self.remote_motions.0.apply_reaffirm(&ev, now_ms);
                }
            }
            xlqy_core::ActorMotionEvent::Stopped(stopped) => {
                if stopped.actor_id == local_actor_id {
                    if self
                        .walker
                        .server_motion
                        .as_ref()
                        .is_some_and(|t| t.accepts_stop(&stopped))
                    {
                        self.walker.pos =
                            glam::Vec2::new(f32::from(stopped.x), f32::from(stopped.y));
                        self.walker.prev_tick_pos = self.walker.pos;
                        self.walker.tick_interpolating = false;
                        self.walker.last_server = self.walker.pos;
                        self.walker.facing =
                            movement_sync::source_direction_vector(stopped.direction);
                        self.walker.moving = false;
                        self.walker.server_motion = None;
                        if let (Some((act, arg, idx)), Some(target)) =
                            (self.walker.pending.clone(), self.walker.pending_target)
                        {
                            if movement_sync::pending_action_in_range(
                                &act,
                                (self.walker.pos.x, self.walker.pos.y),
                                (target.x, target.y),
                            ) {
                                self.actions.push(&act, &arg, idx);
                                self.walker.pending = None;
                                self.walker.pending_target = None;
                                self.walker.target = None;
                                self.walker.waypoints.clear();
                                self.walker.route_destination = None;
                                self.walker.path_waiting = false;
                            }
                        }
                    }
                } else {
                    self.remote_motions.0.apply_stop(&stopped, now_ms);
                }
            }
        }
    }
}
