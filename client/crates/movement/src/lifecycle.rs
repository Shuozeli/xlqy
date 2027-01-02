//! Source Run packet lifecycle: waypoint checkpoints and DoStand.

use glam::Vec2;

use crate::{facing_direction, source_point, MoveCommand, Outbox, Walker};

pub fn send_move_checkpoint(walker: &mut Walker, out: &mut Outbox) {
    let (x, y) = source_point(walker.pos);
    out.push(MoveCommand::Move { x, y });
    walker.last_sent = Vec2::new(f32::from(x), f32::from(y));
    walker.checkpoint_elapsed = 0.0;
}

/// The source coordinate the server would record for `pos`.
pub fn reported_position(pos: Vec2) -> (f32, f32) {
    let (x, y) = source_point(pos);
    (f32::from(x), f32::from(y))
}

/// Stopping a Run between source waypoints for an entity interaction (or a
/// click on an entity that supersedes the Run). The server validates the
/// interaction from its last accepted checkpoint and DoStand carries no
/// position, so report the stop point first, the same as the text client's
/// navigator. Without it the server still holds the previous waypoint (up
/// to 128x64 behind): the talk is refused as out of range, and the next Run
/// can sit at the 220 px confirmation leash of that stale point forever.
pub fn report_stop_point(walker: &mut Walker, out: &mut Outbox) {
    if walker.run_active && walker.pos.distance(walker.last_sent) > 0.5 {
        send_move_checkpoint(walker, out);
        walker.pos = walker.last_sent;
    }
}

/// Source `DoStand` from a command (停止, disengage, an appearance action):
/// end any Run at its reported stop point and drop the whole movement and
/// interaction lifecycle. Returns the Stand's source position and facing.
pub fn stand_in_place(walker: &mut Walker, out: &mut Outbox) -> (u16, u16, u8) {
    report_stop_point(walker, out);
    walker.target = None;
    walker.waypoints.clear();
    walker.route_destination = None;
    walker.pending_source_destination = None;
    // A Stand cancels the whole source movement/interaction lifecycle. In
    // particular, invalidate an in-flight path request here: its eventual
    // reply is intentionally ignored once route_destination is cleared, so
    // leaving path_waiting=true would make the authoritative StateView
    // report a run that can never settle.
    walker.path_waiting = false;
    walker.pending = None;
    walker.pending_target = None;
    walker.hold = Default::default();
    walker.run_active = false;
    walker.moving = false;
    let (x, y) = source_point(walker.pos);
    (x, y, facing_direction(walker.facing))
}

pub fn finish_source_run(walker: &mut Walker, out: &mut Outbox) {
    walker.pending_source_destination = None;
    if !walker.run_active {
        return;
    }
    // Source DoStand sends only NM_SPC_STAND, but this server keeps the last
    // accepted checkpoint, ignores the Stand's x/y and drops any Pos once
    // the actor stands. A stop between path points is therefore reported
    // first; otherwise the standing hero stays up to a cell ahead of the
    // server for good (0.8.9 prologue: predicted 21224,13096 against
    // confirmed 21184,13076 for 270 s).
    report_stop_point(walker, out);
    let (x, y) = source_point(walker.pos);
    out.push(MoveCommand::Stand {
        x,
        y,
        direction: facing_direction(walker.facing),
    });
    walker.hold = Default::default();
    walker.run_active = false;
    walker.checkpoint_elapsed = 0.0;
    walker.moving = false;
}

/// Only an actual Run cancels SitDown. A failed/pending path is not a Run,
/// and unrelated cast/attack clips retain their own completion policy.
pub fn reconcile_run_pose(walker: &mut Walker) {
    if walker.run_active || walker.moving {
        get_up(walker);
    }
}

/// Up from 打坐 at once, as `DoStand` does; the server gets its own Stand.
/// It does not answer the owner's, and nobody jumps while sitting.
pub fn get_up(walker: &mut Walker) {
    if walker.act == "打坐" {
        walker.act.clear();
        walker.act_started_at = 0.0;
        walker.act_until = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn getting_up_ends_the_sitting_pose_and_no_other() {
        for (act, left) in [("打坐", ""), ("跳跃", "跳跃")] {
            // Arrange
            let mut walker = Walker {
                act: act.into(),
                act_until: f64::INFINITY,
                ..Default::default()
            };

            // Act
            get_up(&mut walker);

            // Assert
            assert_eq!(walker.act, left);
            assert_eq!(walker.act_until.is_infinite(), !left.is_empty());
        }
    }
}
