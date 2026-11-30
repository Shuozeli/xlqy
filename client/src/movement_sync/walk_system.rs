//! Per-frame local owner movement in whole 40 ms source ticks.

use bevy::prelude::*;

use super::{finish_source_run, source_direction_vector, MapGrid, Walker};
use crate::runtime::inbox::FBS_WORLD;
use crate::{clock::RenderTimeline, control_state, movement_sync, net, Actions};

pub(crate) fn walk_system(
    timeline: Res<RenderTimeline>,
    mut walker: ResMut<Walker>,
    mut actions: ResMut<Actions>,
    grid: Res<MapGrid>,
) {
    // Alt+click: DoJump, then OnJump owns the hero until it lands.
    let (now, delta) = (timeline.now_seconds(), timeline.delta_seconds());
    // One source game tick clock for the hero and the MoveMap camera.
    super::route_ticks::advance_clock(&mut walker, delta);
    if super::jump::step(&mut walker, &grid, now, delta) {
        return;
    }
    if walker.pending.is_none() {
        walker.pending_unrouted = false;
    }
    // Source AI DoRun(m_Object) after the server refused a basic-attack
    // repeat that an open route can still approach.
    if let Some((target_id, target)) = super::attack_chase::refused_repeat_chase(&mut walker) {
        super::interact_or_request_approach(
            &mut walker,
            &mut actions,
            "attack",
            &target_id,
            target,
        );
    }
    // A corpse or resource that vanished (or was taken) while we walk to it
    // drops the pending action; the walk itself continues like source DoRun
    // after DeleteSpcObj clears m_Object.
    if let Some((action, argument, _)) = walker.pending.as_ref() {
        let valid = FBS_WORLD.lock().unwrap().as_ref().is_none_or(|world| {
            crate::entity_interaction::pending_entity_action_valid(world, action, argument)
        });
        if !valid {
            walker.pending = None;
            walker.pending_target = None;
        }
    }
    if let Some(track) = walker.server_motion.as_ref() {
        let now_ms = timeline.now.as_millis().try_into().unwrap_or(u64::MAX);
        let sample = track.sample(now_ms);
        let next = Vec2::new(sample.position.x, sample.position.y);
        if next != walker.pos {
            walker.anim += timeline.delta_seconds() * 9.0;
        }
        walker.pos = next;
        walker.facing = source_direction_vector(sample.direction);
        walker.moving = sample.moving;
        movement_sync::reconcile_run_pose(&mut walker);
        // An authoritative motion Plan can reach its sampled endpoint without
        // a separate Stop event becoming observable while the browser clock
        // is paused. The original client completes DoWithObject as soon as
        // the moving actor enters the strict action rectangle, so finalize the
        // retained interaction from this authoritative sample as well. Send a
        // typed Stand before the action to terminate any remaining server
        // motion at the exact sampled position.
        if let (Some((action, argument, index)), Some(interaction_target)) =
            (walker.pending.clone(), walker.pending_target)
        {
            if movement_sync::pending_action_in_range(
                &action,
                (walker.pos.x, walker.pos.y),
                (interaction_target.x, interaction_target.y),
            ) {
                let direction =
                    xlqy_core::source_direction_from_vector(walker.facing.x, walker.facing.y);
                net::send_stand(
                    xlqy_core::source_coordinate(walker.pos.x),
                    xlqy_core::source_coordinate(walker.pos.y),
                    direction,
                );
                actions.push(&action, &argument, index);
                walker.pending = None;
                walker.pending_target = None;
                walker.target = None;
                walker.waypoints.clear();
                walker.route_destination = None;
                walker.path_waiting = false;
                walker.server_motion = None;
                walker.run_active = false;
                walker.checkpoint_elapsed = 0.0;
                walker.moving = false;
            }
        }
        return;
    }
    // Source KmNpc::OnRun: DoStand as soon as 定身/眩晕 is active.
    if control_state::interrupt_run(&mut walker) {
        return;
    }
    // Source DoRun finds its path synchronously: a route requested this
    // frame (click, retarget, retry) is applied before the first step.
    super::resolve_route(&mut walker, &grid);
    let Some(target) = walker.target else {
        if walker.run_active && walker.path_waiting {
            // Source FindPath is synchronous; the Web adapter holds at this
            // waypoint while its correlated typed HTTP path reply is pending.
            // The source actor never leaves NPC_RUN here (OnRun re-finds the
            // path and keeps calling NextFrame), so keep the run/fly pose.
            walker.moving = true;
            return;
        }
        finish_source_run(&mut walker);
        return;
    };
    let to = target - walker.pos;
    let dist = to.length();
    let speed = movement_sync::current_run_speed();

    if dist > 1.0 {
        walker.facing = to / dist;
    }
    // fire a pending entity action as soon as we're within reach (don't need to
    // stand exactly on it)
    if let Some((a, arg, idx)) = walker.pending.clone() {
        let interaction_target = walker.pending_target.unwrap_or(target);
        if walker.pending_unrouted
            || movement_sync::pending_action_in_range(
                &a,
                movement_sync::reported_position(walker.pos),
                (interaction_target.x, interaction_target.y),
            )
        {
            movement_sync::report_stop_point(&mut walker);
            finish_source_run(&mut walker);
            actions.push(&a, &arg, idx);
            walker.pending = None;
            walker.pending_target = None;
            walker.pending_unrouted = false;
            walker.target = None;
            walker.waypoints.clear();
            walker.route_destination = None;
            return;
        }
    }

    if !walker.run_active {
        let requested = walker.route_destination.map(|point| (point.x, point.y));
        let (dest_x, dest_y) =
            xlqy_core::navigation::source_run_destination(requested, (target.x, target.y));
        net::send_run(
            xlqy_core::source_coordinate(walker.pos.x),
            xlqy_core::source_coordinate(walker.pos.y),
            xlqy_core::source_coordinate(dest_x),
            xlqy_core::source_coordinate(dest_y),
            speed,
        );
        walker.run_active = true;
        movement_sync::reconcile_run_pose(&mut walker);
        walker.checkpoint_elapsed = 0.0;
        walker.last_sent = walker.pos;
    }

    // Source KmNpc::OnRun once per whole 40 ms tick of the shared source
    // clock, holding at the confirmation leash (shared with the text client).
    // Every route comes from source FindPath over the server's own static
    // grid (locally, or from the server without one), so no second wall
    // check here: the server validates each step and corrects a rejection.
    let ticks = walker.frame_ticks;
    super::route_ticks::run(&mut walker, &mut actions, &grid, speed, ticks);
}
