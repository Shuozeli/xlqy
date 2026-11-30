//! `DoJump` from the requested ground point and the per-tick `OnJump`.

use bevy::prelude::*;
use xlqy_core::jump::{check_jump, JumpPose, JumpRefusal, JumpRequest, JUMP_ACTION};

use super::super::{MapGrid, Walker};
use super::LocalJump;

const TICK_SECONDS: f32 = xlqy_core::SOURCE_TICK_MS / 1_000.0;
/// The 10-frame clip at 80 ms per frame.
const JUMP_ACTION_SECONDS: f64 = 0.8;

fn point(position: Vec2) -> (i32, i32) {
    (
        i32::from(xlqy_core::source_coordinate(position.x)),
        i32::from(xlqy_core::source_coordinate(position.y)),
    )
}

fn source_point(position: (i32, i32)) -> (u16, u16) {
    (
        position.0.clamp(0, i32::from(u16::MAX)) as u16,
        position.1.clamp(0, i32::from(u16::MAX)) as u16,
    )
}

/// `KmNpc::DoJump` for the owner. On success `send` receives the encoded
/// `C2sJump`; the run (if any) is replaced without a Stand, as the source
/// `ChangeState(NPC_JUMP)` does.
pub(crate) fn start(
    walker: &mut Walker,
    world: &xlqy_core::WorldSnapshot,
    grid: &MapGrid,
    dest: Vec2,
    now: f64,
    send: &mut impl FnMut(Vec<u8>),
) -> Result<(), JumpRefusal> {
    let busy = world.char.dead
        || world.on_sale
        || walker.server_motion.is_some()
        || walker.jump.is_some()
        || (!walker.act.is_empty() && walker.act_until > now);
    let request = JumpRequest {
        from: point(walker.pos),
        dest: point(dest),
        pose: if busy {
            JumpPose::Busy
        } else {
            JumpPose::StandOrRun
        },
        cooling_down: walker.control.jump_cooldown_ticks() > 0,
        mounted: world.char.mount,
        rooted: walker.control.rooted(),
        stunned: walker.control.stunned(),
        thew: world.char.thew[0],
    };
    let flight = check_jump(&request, |x, y| grid.is_blocked(x as f32, y as f32))?;
    let (from, to) = (source_point(request.from), source_point(request.dest));
    send(xlqy_wire::encode_jump(from.0, from.1, to.0, to.1));
    walker.target = None;
    walker.waypoints.clear();
    walker.route_destination = None;
    walker.pending_source_destination = None;
    walker.path_waiting = false;
    walker.pending = None;
    walker.pending_target = None;
    walker.run_active = false;
    walker.checkpoint_elapsed = 0.0;
    walker.moving = false;
    let heading = dest - walker.pos;
    if heading.length() > 0.5 {
        walker.facing = heading.normalize();
    }
    walker.act = JUMP_ACTION.into();
    walker.act_started_at = now;
    walker.act_until = now + JUMP_ACTION_SECONDS;
    walker.control.start_jump_cooldown(now);
    walker.control.set_in_flight(true);
    walker.jump = Some(LocalJump {
        flight,
        tick_carry: 0.0,
        applied: walker.pos,
    });
    Ok(())
}

/// Advance the owner's flight by `delta` seconds of whole 40 ms ticks and
/// return the `NM_SPC_POS` checkpoints those ticks produced.
pub(crate) fn advance(walker: &mut Walker, delta: f32) -> Vec<(u16, u16)> {
    let Some(mut jump) = walker.jump.take() else {
        return Vec::new();
    };
    if walker.pos != jump.applied {
        // Relocated by the server (rejected checkpoint) or a resync.
        walker.control.set_in_flight(false);
        return Vec::new();
    }
    // A suspended tab may resume with a long delta: at most five ticks.
    jump.tick_carry = (jump.tick_carry + delta.max(0.0)).min(TICK_SECONDS * 5.0);
    let mut checkpoints = Vec::new();
    let mut landed = false;
    while jump.tick_carry >= TICK_SECONDS && !landed {
        jump.tick_carry -= TICK_SECONDS;
        let tick = jump.flight.tick();
        walker.pos = Vec2::new(tick.position.0 as f32, tick.position.1 as f32);
        if let Some(checkpoint) = tick.checkpoint {
            let checkpoint = source_point(checkpoint);
            walker.last_sent = Vec2::new(f32::from(checkpoint.0), f32::from(checkpoint.1));
            checkpoints.push(checkpoint);
        }
        landed = tick.landed;
    }
    jump.applied = walker.pos;
    if landed {
        // OnJump frame 0: ChangeState(NPC_STAND), which sends nothing.
        walker.control.set_in_flight(false);
    } else {
        walker.jump = Some(jump);
    }
    checkpoints
}
