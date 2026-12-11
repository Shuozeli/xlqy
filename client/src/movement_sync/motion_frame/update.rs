use super::MotionFrame;
use crate::movement_sync::{source_direction_vector, Walker};
use crate::{Actions, RemoteMotions, ServerTimeline};
use bevy::prelude::Vec2;

pub(crate) fn apply_frame(
    frame: MotionFrame<'_>,
    walker: &mut Walker,
    remote_motions: &mut RemoteMotions,
    server_timeline: &ServerTimeline,
    actions: &mut Actions,
) {
    // EnterMap/teleport establishes the map and origin before any accepted
    // path in the same browser frame is interpreted or sampled.
    super::baseline::apply(frame.world, frame.placement_revision, walker);
    let now_ms = frame.now_ms;
    let local_actor_id = Some(format!("entity/player/{}", frame.world.char.name));
    let current_map = &frame.world.char.map;
    remote_motions.0.set_map(current_map);
    let remote_jumps = std::mem::take(&mut *crate::runtime::inbox::REMOTE_JUMP_INBOX.lock().unwrap());
    for jump in remote_jumps {
        if local_actor_id.as_deref() != Some(jump.entity_id.as_str()) {
            remote_motions.0.apply_jump(&jump, now_ms);
        }
    }
    for event in frame.events {
        match event {
            xlqy_core::ActorMotionEvent::Reset => {
                remote_motions.0.reset(current_map);
                walker.server_motion = None;
            }
            xlqy_core::ActorMotionEvent::Plan(plan) => {
                if local_actor_id.as_deref() == Some(plan.actor_id.as_str()) {
                    if plan.map_id != walker.last_map
                        || walker
                            .server_motion
                            .as_ref()
                            .is_some_and(|current| current.movement_id() >= plan.movement_id)
                    {
                        continue;
                    }
                    let local_started_at_ms = server_timeline
                        .0
                        .local_time_for(plan.server_started_at_ms, now_ms);
                    if let Some(track) = xlqy_core::ActorMotionTrack::new(plan, local_started_at_ms)
                    {
                        let sample = track.sample(now_ms);
                        walker.pos = Vec2::new(sample.position.x, sample.position.y);
                        walker.prev_tick_pos = walker.pos;
                        walker.tick_interpolating = false;
                        walker.last_server = walker.pos;
                        walker.have_pos = true;
                        walker.target = None;
                        walker.waypoints.clear();
                        walker.route_destination = None;
                        walker.pending_source_destination = None;
                        walker.path_waiting = false;
                        // The local click-to-interact adapter owns this intent
                        // until the authoritative route reaches the source
                        // action rectangle. A movement Plan replaces local
                        // prediction, but must not discard the pending talk,
                        // attack, pickup, or resource action that requested
                        // that same route.
                        walker.run_active = false;
                        walker.checkpoint_elapsed = 0.0;
                        walker.server_motion = Some(track);
                    }
                } else {
                    let local_started_at_ms = server_timeline
                        .0
                        .local_time_for(plan.server_started_at_ms, now_ms);
                    remote_motions.0.apply_plan_blended(plan, local_started_at_ms, now_ms);
                }
            }
            xlqy_core::ActorMotionEvent::Reaffirmed(event) => {
                if local_actor_id.as_deref() == Some(event.actor_id.as_str()) {
                    if event.map_id == walker.last_map {
                        if let Some(track) = walker.server_motion.as_mut() {
                            track.apply_reaffirm(&event, now_ms);
                        }
                    }
                } else {
                    remote_motions.0.apply_reaffirm(&event, now_ms);
                }
            }
            xlqy_core::ActorMotionEvent::Stopped(stopped) => {
                if local_actor_id.as_deref() == Some(stopped.actor_id.as_str()) {
                    if walker
                        .server_motion
                        .as_ref()
                        .is_some_and(|track| track.accepts_stop(&stopped))
                    {
                        walker.pos = Vec2::new(f32::from(stopped.x), f32::from(stopped.y));
                        walker.prev_tick_pos = walker.pos;
                        walker.tick_interpolating = false;
                        walker.last_server = walker.pos;
                        walker.facing = source_direction_vector(stopped.direction);
                        walker.moving = false;
                        walker.server_motion = None;
                        if let (Some((action, argument, index)), Some(target)) =
                            (walker.pending.clone(), walker.pending_target)
                        {
                            if crate::movement_sync::pending_action_in_range(
                                &action,
                                (walker.pos.x, walker.pos.y),
                                (target.x, target.y),
                            ) {
                                actions.push(&action, &argument, index);
                                walker.pending = None;
                                walker.pending_target = None;
                                walker.target = None;
                                walker.waypoints.clear();
                                walker.route_destination = None;
                                walker.path_waiting = false;
                            }
                        }
                    }
                } else {
                    remote_motions.0.apply_stop(&stopped, now_ms);
                }
            }
        }
    }
}
