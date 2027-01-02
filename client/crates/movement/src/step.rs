//! One display frame of local owner movement in whole 40 ms source ticks
//! (`KmNpc::OnRun` for the hero), after the client advanced the tick clock.

use glam::Vec2;
use xlqy_core::navigation::{pending_action_in_range, source_run_destination};

use crate::{
    facing_direction, finish_source_run, interrupt_run, reconcile_run_pose, report_stop_point,
    reported_position, resolve_route, run_ticks, source_direction_vector, source_point,
    MoveCommand, NavGrid, Outbox, RouteWorld, Walker,
};

/// The frame's clock and the Run speed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepFrame {
    /// Render-clock milliseconds (samples a server-owned route).
    pub now_ms: u64,
    pub delta_seconds: f32,
    /// The server's effective `m_Speed`.
    pub speed: u8,
}

fn act(action: String, argument: String, index: u64) -> MoveCommand {
    MoveCommand::Act {
        action,
        argument,
        index,
    }
}

/// A server-authored assistant/script route owns the hero: sample it, and
/// complete a retained interaction once the sample enters its rectangle.
fn follow_server_motion(walker: &mut Walker, frame: StepFrame, out: &mut Outbox) {
    let Some(track) = walker.server_motion.as_ref() else {
        return;
    };
    let sample = track.sample(frame.now_ms);
    let next = Vec2::new(sample.position.x, sample.position.y);
    if next != walker.pos {
        walker.anim += frame.delta_seconds * 9.0;
    }
    walker.pos = next;
    walker.facing = source_direction_vector(sample.direction);
    walker.moving = sample.moving;
    reconcile_run_pose(walker);
    // An authoritative motion Plan can reach its sampled endpoint without
    // a separate Stop event becoming observable while the browser clock
    // is paused. The original client completes DoWithObject as soon as
    // the moving actor enters the strict action rectangle, so finalize the
    // retained interaction from this authoritative sample as well. Send a
    // typed Stand before the action to terminate any remaining server
    // motion at the exact sampled position.
    let (Some((action, argument, index)), Some(interaction_target)) =
        (walker.pending.clone(), walker.pending_target)
    else {
        return;
    };
    if !pending_action_in_range(
        &action,
        (walker.pos.x, walker.pos.y),
        (interaction_target.x, interaction_target.y),
    ) {
        return;
    }
    let (x, y) = source_point(walker.pos);
    out.push(MoveCommand::Stand {
        x,
        y,
        direction: facing_direction(walker.facing),
    });
    out.push(act(action, argument, index));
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

/// The walk step after the clock advanced (`advance_clock`) and the client
/// handled its own jump, chase and pending-target validity.
pub fn walk_step(
    walker: &mut Walker,
    frame: StepFrame,
    grid: &dyn NavGrid,
    world: &dyn RouteWorld,
    out: &mut Outbox,
) {
    advance_run(walker, frame, grid, world, out);
    walker.settle_run_direction();
}

fn advance_run(
    walker: &mut Walker,
    frame: StepFrame,
    grid: &dyn NavGrid,
    world: &dyn RouteWorld,
    out: &mut Outbox,
) {
    if walker.server_motion.is_some() {
        follow_server_motion(walker, frame, out);
        return;
    }
    // Source KmNpc::OnRun: DoStand as soon as 定身/眩晕 is active.
    if interrupt_run(walker, out) {
        return;
    }
    // Source DoRun finds its path synchronously: a route requested this
    // frame (click, retarget, retry) is applied before the first step.
    resolve_route(walker, grid, world, out);
    let Some(target) = walker.target else {
        if walker.run_active && walker.path_waiting {
            // Source FindPath is synchronous; the client holds at this
            // waypoint while its correlated typed path reply is pending.
            // The source actor never leaves NPC_RUN here (OnRun re-finds the
            // path and keeps calling NextFrame), so keep the run/fly pose.
            walker.moving = true;
            return;
        }
        finish_source_run(walker, out);
        return;
    };
    let to = target - walker.pos;
    let dist = to.length();
    if dist > 1.0 {
        walker.facing = to / dist;
    }
    // fire a pending entity action as soon as we're within reach (don't need to
    // stand exactly on it)
    if let Some((action, argument, index)) = walker.pending.clone() {
        let interaction_target = walker.pending_target.unwrap_or(target);
        if walker.pending_unrouted
            || pending_action_in_range(
                &action,
                reported_position(walker.pos),
                (interaction_target.x, interaction_target.y),
            )
        {
            report_stop_point(walker, out);
            finish_source_run(walker, out);
            out.push(act(action, argument, index));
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
        let (dest_x, dest_y) = source_run_destination(requested, (target.x, target.y));
        let (x, y) = source_point(walker.pos);
        let (dest_x, dest_y) = source_point(Vec2::new(dest_x, dest_y));
        out.push(MoveCommand::Run {
            x,
            y,
            dest_x,
            dest_y,
            speed: frame.speed,
        });
        walker.hold = Default::default();
        walker.run_active = true;
        reconcile_run_pose(walker);
        walker.checkpoint_elapsed = 0.0;
        walker.last_sent = walker.pos;
    }
    // Source KmNpc::OnRun once per whole 40 ms tick of the shared source
    // clock, holding at the confirmation leash (shared with the text client).
    // Every route comes from source FindPath over the server's own static
    // grid (locally, or from the server without one), so no second wall
    // check here: the server validates each step and corrects a rejection.
    let ticks = walker.frame_ticks;
    run_ticks(walker, grid, world, frame.speed, ticks, out);
}
