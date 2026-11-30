//! The local hero's Run on the shared 40 ms source tick clock.
//!
//! Source `KmGame::Activate` (`GameMain.cpp:142-181`) runs `m_Spc.Activate()`
//! (`KmNpc::OnRun`: one step of `speed * 2, speed`) and then `MoveMap()` in
//! the same game tick, so the hero and the smooth-scroll camera always move
//! together and the hero never steps back on screen. One clock here counts
//! the ticks each display frame covers; the walker spends them one source
//! tick at a time (arrival at a path point and the next step share a tick,
//! as in `OnRun`) and records where each tick left the hero, and the camera
//! steps the same ticks toward those points.

use bevy::prelude::*;

use super::{finish_source_run, send_move_checkpoint, MapGrid, Walker};
use crate::{movement_sync, Actions};

const TICK_SECONDS: f32 = xlqy_core::SOURCE_TICK_MS / 1_000.0;
/// A suspended tab resumes with a multi-second delta: one frame covers at
/// most a few ticks (one path cell), like the former per-run carry.
const MAX_FRAME_TICKS: f32 = 5.0;
/// Zero-length path points (a re-path from the current cell) are passed
/// without spending a tick; bound them so a degenerate path cannot spin.
const MAX_ZERO_LENGTH_POINTS: u32 = 8;

/// Count the source ticks this display frame covers.
pub(crate) fn advance_clock(walker: &mut Walker, frame_seconds: f32) {
    let carry = (walker.tick_carry + frame_seconds.max(0.0)).min(TICK_SECONDS * MAX_FRAME_TICKS);
    let ticks = (carry / TICK_SECONDS).floor();
    walker.tick_carry = carry - ticks * TICK_SECONDS;
    walker.frame_ticks = ticks as u32;
    walker.tick_origin = walker.pos;
    if walker.frame_ticks > 0 || walker.server_motion.is_some() || walker.jump.is_some() {
        walker.prev_tick_pos = walker.pos;
        walker.tick_interpolating = false;
    }
    walker.tick_positions.clear();
}

/// Spend `ticks` source ticks on the current route.
pub(super) fn run(
    walker: &mut Walker,
    actions: &mut Actions,
    grid: &MapGrid,
    speed: u8,
    ticks: u32,
) {
    // En route: a display frame between two ticks keeps the run pose.
    walker.moving = true;
    let mut left = ticks;
    let mut zero_length = 0;
    while left > 0 && zero_length < MAX_ZERO_LENGTH_POINTS {
        let Some(target) = walker.target else {
            return;
        };
        let step = xlqy_core::advance_source_ticks(
            (walker.pos.x, walker.pos.y),
            (target.x, target.y),
            speed,
            1,
        );
        let next = Vec2::new(step.step.x, step.step.y);
        if next.distance(walker.last_server) > xlqy_core::navigation::MOVE_LEASH {
            // Unconfirmed too far ahead: pause at the leash.
            walker.moving = false;
            return;
        }
        if step.ticks_used == 0 {
            zero_length += 1;
        } else {
            left -= 1;
            walker.anim += TICK_SECONDS * 9.0;
            walker.prev_tick_pos = walker.pos;
            walker.pos = next;
            walker.tick_interpolating = true;
            walker.tick_positions.push(next);
        }
        if step.step.reached && !arrive(walker, actions, grid) {
            return;
        }
    }
}

/// Source `OnRun` reaching its next path point. Returns whether the Run
/// continues toward another point in this same tick sequence.
fn arrive(walker: &mut Walker, actions: &mut Actions, grid: &MapGrid) -> bool {
    // Canvas reports every completed source waypoint immediately. Waiting
    // for the periodic timer can merge two turns into one straight chord
    // that crosses a building even though both route segments are valid.
    if walker.pos.distance(walker.last_sent) > 0.5 {
        send_move_checkpoint(walker);
    }
    if walker.waypoints.is_empty() {
        walker.target = None;
        finish_source_run(walker);
        if let Some((a, arg, idx)) = walker.pending.clone() {
            let interaction_target = walker.pending_target.unwrap_or(walker.pos);
            let here = (walker.pos.x, walker.pos.y);
            let there = (interaction_target.x, interaction_target.y);
            // The authoritative route ended here outside the strict box
            // (its target cell is occupied or blocked): the source AI's
            // next DoRun finds no closer cell and DoWithObject swings
            // from here, as for a refused route (InteractHere).
            if movement_sync::pending_action_in_range(&a, here, there)
                || xlqy_core::navigation::source_unrouted_action_in_reach(&a, here, there)
            {
                actions.push(&a, &arg, idx);
            }
        }
        walker.pending = None;
        walker.pending_target = None;
        walker.route_destination = None;
        return false;
    }
    if let Some(destination) = walker.pending_source_destination.take() {
        walker.route_destination = Some(destination);
        walker.path_waiting = true;
        walker.target = None;
        walker.waypoints.clear();
        // KmNpc::OnRun re-finds the path in NPC_RUN: no stand frame.
        walker.moving = true;
        super::request_route(walker, destination);
        super::resolve_route(walker, grid);
        return walker.target.is_some();
    }
    let next_target = walker.waypoints.remove(0);
    let next_segment = next_target - walker.pos;
    if next_segment.length() > 1.0 {
        walker.facing = next_segment.normalize();
    }
    walker.target = Some(next_target);
    // Source KmNpc::OnRun remains in NPC_RUN while advancing to the next
    // path point: reaching one must not project a Stand between points.
    walker.moving = true;
    true
}
