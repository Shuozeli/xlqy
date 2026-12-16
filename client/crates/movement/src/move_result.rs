//! Server validation of the owner's locally routed Run.
//!
//! Routes are found on the client; the server checks every Run and
//! checkpoint against its own grid. An accepted result advances the
//! confirmation leash; a rejection is the reconcile point that corrects any
//! local route the server would not allow.

use glam::Vec2;

use crate::{facing_direction, MoveCommand, Outbox, Walker};

/// Apply one `MoveResult` checkpoint at source point (`x`, `y`).
pub fn apply_move_result(
    walker: &mut Walker,
    (x, y): (u16, u16),
    accepted: bool,
    out: &mut Outbox,
) {
    let server = Vec2::new(f32::from(x), f32::from(y));
    walker.last_server = server;
    if accepted {
        return;
    }
    // A rejected Run or checkpoint invalidates the whole prediction. Source
    // KmGame::RecvSpcPos does SetPos + DoStand, and DoStand sends
    // NM_SPC_STAND: the server leaves its Run state and broadcasts the
    // stand, so other players stop seeing the old route.
    let was_running = walker.run_active;
    walker.pos = server;
    walker.prev_tick_pos = server;
    walker.tick_interpolating = false;
    if was_running {
        out.push(MoveCommand::Stand {
            x,
            y,
            direction: facing_direction(walker.facing),
        });
    }
    walker.have_pos = true;
    // A refused jump stops even when the hero has not left the ground yet:
    // a flight played to its end would stand where the server is not.
    if walker.jump.take().is_some() {
        walker.control.set_in_flight(false);
        walker.act.clear();
        walker.act_until = 0.0;
    }
    walker.target = None;
    walker.waypoints.clear();
    walker.route_destination = None;
    walker.pending_source_destination = None;
    walker.route_request = None;
    walker.path_waiting = false;
    walker.pending = None;
    walker.pending_target = None;
    walker.last_sent = server;
    walker.run_active = false;
    walker.checkpoint_elapsed = 0.0;
    walker.moving = false;
}
