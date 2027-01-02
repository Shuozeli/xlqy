//! The local hero's Run on the shared 40 ms source tick clock.
//!
//! Source `KmGame::Activate` (`GameMain.cpp:142-181`) runs `m_Spc.Activate()`
//! (`KmNpc::OnRun`: one step of `speed * 2, speed`) and then `MoveMap()` in
//! the same game tick, so the hero and the smooth-scroll camera always move
//! together and the hero never steps back on screen. One clock here counts
//! the ticks each display frame covers; the walker spends them one source
//! tick at a time (arrival at a path point and the next step share a tick,
//! as in `OnRun`) and records where each tick left the hero, so a camera can
//! step the same ticks toward those points.

use glam::Vec2;
use xlqy_core::navigation::route_frame::{prediction_limit, RunHold, LEASH_RETRY_TICKS};
use xlqy_core::navigation::{pending_action_in_range, source_unrouted_action_in_reach};

use crate::{
    finish_source_run, request_route, resolve_route, send_move_checkpoint, MoveCommand, NavGrid,
    Outbox, RouteWorld, Walker,
};

const TICK_SECONDS: f32 = xlqy_core::SOURCE_TICK_MS / 1_000.0;
/// A suspended tab resumes with a multi-second delta: one frame covers at
/// most a few ticks (one path cell), like the former per-run carry.
const MAX_FRAME_TICKS: f32 = 5.0;
/// Zero-length path points (a re-path from the current cell) are passed
/// without spending a tick; bound them so a degenerate path cannot spin.
const MAX_ZERO_LENGTH_POINTS: u32 = 8;

/// Count the source ticks this display frame covers.
pub fn advance_clock(walker: &mut Walker, frame_seconds: f32) {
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

enum TickPlan {
    Hold { next: RunHold, report: Option<Vec2> },
    Advance(xlqy_core::movement::SourceTickStep),
}

fn plan_tick(walker: &Walker, target: Vec2, speed: u8, remaining: u32) -> TickPlan {
    let step = xlqy_core::advance_source_ticks(walker.pos.into(), target.into(), speed, 1);
    let next = Vec2::new(step.step.x, step.step.y);
    if next.distance(walker.last_server) <= prediction_limit(speed) {
        return TickPlan::Advance(step);
    }
    let decision = walker.hold.waiting(remaining);
    let report = (decision.retry && walker.run_active).then(|| {
        walker
            .pending_source_destination
            .or(walker.route_destination)
            .unwrap_or(target)
    });
    TickPlan::Hold {
        next: decision.next,
        report,
    }
}

/// Spend `ticks` source ticks on the current route.
pub fn run_ticks(
    walker: &mut Walker,
    grid: &dyn NavGrid,
    world: &dyn RouteWorld,
    speed: u8,
    ticks: u32,
    out: &mut Outbox,
) {
    // En route: a display frame between two ticks keeps the pose of the last
    // tick. The source never leaves NPC_RUN for a confirmation, so a short
    // hold at the leash keeps running too: standing on tick frames and
    // running on the frames between them flashed the stand pose and
    // restarted the run clip several times per hold.
    walker.moving = walker.hold.ticks() < LEASH_RETRY_TICKS;
    let mut left = ticks;
    let mut zero_length = 0;
    while left > 0 && zero_length < MAX_ZERO_LENGTH_POINTS {
        let Some(target) = walker.target else {
            return;
        };
        let step = match plan_tick(walker, target, speed, left) {
            TickPlan::Advance(step) => step,
            TickPlan::Hold { next, report } => {
                walker.hold = next;
                walker.moving = next.ticks() < LEASH_RETRY_TICKS;
                // Stand drops Move silently. Reassert Run first and wait
                // for the server to advance the confirmation boundary.
                if let Some(destination) = report {
                    crate::retarget::send_run(walker, destination, speed, out);
                    send_move_checkpoint(walker, out);
                }
                return;
            }
        };
        let next = Vec2::new(step.step.x, step.step.y);
        walker.hold = Default::default();
        walker.moving = true;
        if step.ticks_used == 0 {
            zero_length += 1;
        } else {
            left -= 1;
            walker.anim += TICK_SECONDS * 9.0;
            walker.run_direction = Some(walker.turn_to_leg(target));
            walker.prev_tick_pos = walker.pos;
            walker.pos = next;
            walker.tick_interpolating = true;
            walker.tick_positions.push(next);
        }
        if step.step.reached && !arrive(walker, grid, world, speed, out) {
            return;
        }
    }
}

enum Arrival {
    Next,
    Repath { destination: Vec2, restart: bool },
    Finish { interact: bool },
}

fn plan_arrival(walker: &Walker) -> Arrival {
    let last = walker.waypoints.is_empty();
    // A ground click during the final leg starts another Run without
    // an intervening Stand. Earlier turns only need a new path.
    if let Some(destination) = walker.pending_source_destination {
        if !last || walker.retarget_at_end {
            return Arrival::Repath {
                destination,
                restart: last,
            };
        }
    }
    if !last {
        return Arrival::Next;
    }
    // At a blocked target cell the source can act from the closest point.
    let interact = walker.pending.as_ref().is_some_and(|(action, _, _)| {
        let here = walker.pos.into();
        let there = walker.pending_target.unwrap_or(walker.pos).into();
        pending_action_in_range(action, here, there)
            || source_unrouted_action_in_reach(action, here, there)
    });
    Arrival::Finish { interact }
}

/// Source `OnRun` reaching its next path point. Returns whether the Run
/// continues toward another point in this same tick sequence.
fn arrive(
    walker: &mut Walker,
    grid: &dyn NavGrid,
    world: &dyn RouteWorld,
    speed: u8,
    out: &mut Outbox,
) -> bool {
    // Canvas reports every completed source waypoint immediately. Waiting
    // for the periodic timer can merge two turns into one straight chord
    // that crosses a building even though both route segments are valid.
    if walker.pos.distance(walker.last_sent) > 0.5 {
        send_move_checkpoint(walker, out);
    }
    match plan_arrival(walker) {
        Arrival::Repath {
            destination,
            restart,
        } => {
            walker.pending_source_destination = None;
            if restart {
                crate::retarget::send_run(walker, destination, speed, out);
            }
            return repath(walker, destination, grid, world, out);
        }
        Arrival::Finish { interact } => {
            walker.target = None;
            finish_source_run(walker, out);
            if let Some((action, argument, index)) = walker.pending.take().filter(|_| interact) {
                out.push(MoveCommand::Act {
                    action,
                    argument,
                    index,
                });
            }
            walker.pending_target = None;
            walker.route_destination = None;
            return false;
        }
        Arrival::Next => {}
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

/// `KmNpc::OnRun` re-finds the path in NPC_RUN: no stand frame.
fn repath(
    walker: &mut Walker,
    destination: Vec2,
    grid: &dyn NavGrid,
    world: &dyn RouteWorld,
    out: &mut Outbox,
) -> bool {
    walker.route_destination = Some(destination);
    walker.path_waiting = true;
    walker.target = None;
    walker.waypoints.clear();
    walker.moving = true;
    request_route(walker, destination, world.mounted());
    resolve_route(walker, grid, world, out);
    walker.target.is_some()
}
