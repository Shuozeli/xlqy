//! Source Run packet lifecycle: waypoint checkpoints and DoStand.

use bevy::prelude::*;

use super::Walker;
use crate::net;

pub(crate) fn send_move_checkpoint(walker: &mut Walker) {
    let x = xlqy_core::source_coordinate(walker.pos.x);
    let y = xlqy_core::source_coordinate(walker.pos.y);
    net::send_move(x, y);
    walker.last_sent = Vec2::new(f32::from(x), f32::from(y));
    walker.checkpoint_elapsed = 0.0;
}

/// The source coordinate the server would record for `pos`.
pub(crate) fn reported_position(pos: Vec2) -> (f32, f32) {
    (
        f32::from(xlqy_core::source_coordinate(pos.x)),
        f32::from(xlqy_core::source_coordinate(pos.y)),
    )
}

/// Stopping a Run between source waypoints for an entity interaction (or a
/// click on an entity that supersedes the Run). The server validates the
/// interaction from its last accepted checkpoint and DoStand carries no
/// position, so report the stop point first, the same as the text client's
/// navigator. Without it the server still holds the previous waypoint (up
/// to 128x64 behind): the talk is refused as out of range, and the next Run
/// can sit at the 220 px confirmation leash of that stale point forever.
pub(crate) fn report_stop_point(walker: &mut Walker) {
    if walker.run_active && walker.pos.distance(walker.last_sent) > 0.5 {
        send_move_checkpoint(walker);
        walker.pos = walker.last_sent;
    }
}

/// Source `DoStand` from a command (停止, disengage, an appearance action):
/// end any Run at its reported stop point and drop the whole movement and
/// interaction lifecycle. Returns the Stand's source position and facing.
pub(crate) fn stand_in_place(walker: &mut Walker) -> (u16, u16, u8) {
    report_stop_point(walker);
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
    walker.run_active = false;
    walker.moving = false;
    (
        xlqy_core::source_coordinate(walker.pos.x),
        xlqy_core::source_coordinate(walker.pos.y),
        xlqy_core::source_direction_from_vector(walker.facing.x, walker.facing.y),
    )
}

pub(crate) fn finish_source_run(walker: &mut Walker) {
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
    report_stop_point(walker);
    let direction = xlqy_core::source_direction_from_vector(walker.facing.x, walker.facing.y);
    net::send_stand(
        xlqy_core::source_coordinate(walker.pos.x),
        xlqy_core::source_coordinate(walker.pos.y),
        direction,
    );
    walker.run_active = false;
    walker.checkpoint_elapsed = 0.0;
    walker.moving = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Five 40 ms foot ticks into a cell from the Run start the server holds
    /// (the 0.8.9 prologue chapter 4 stall: predicted 21224,13096 against
    /// confirmed 21184,13076).
    fn running_between_waypoints() -> Walker {
        let start = Vec2::new(21_184.0, 13_076.0);
        Walker {
            pos: Vec2::new(21_224.0, 13_096.0),
            have_pos: true,
            target: Some(Vec2::new(21_248.0, 13_108.0)),
            last_sent: start,
            last_server: start,
            run_active: true,
            moving: true,
            ..Default::default()
        }
    }

    #[test]
    fn a_run_stopped_between_waypoints_reports_the_stop_point() {
        // Arrange
        let mut walker = running_between_waypoints();

        // Act
        finish_source_run(&mut walker);

        // Assert: the server is told where the hero stands.
        assert_eq!(walker.last_sent, Vec2::new(21_224.0, 13_096.0));
        assert_eq!(walker.pos, walker.last_sent);
        assert!(!walker.run_active);
    }

    #[test]
    fn a_stand_command_between_waypoints_is_confirmed_by_the_server() {
        // Arrange: 停止/disengage while the Run is between two path points.
        let mut walker = running_between_waypoints();
        let (x, y, _) = stand_in_place(&mut walker);

        // Act: the server accepts the reported stop point.
        super::super::move_result::apply_move_result(&mut walker, (x, y), true);

        // Assert: predicted and confirmed agree while standing.
        assert_eq!((x, y), (21_224, 13_096));
        assert_eq!(walker.pos, walker.last_server);
        assert!(!walker.run_active && !walker.moving && walker.target.is_none());
    }

    #[test]
    fn a_stand_without_a_run_sends_no_checkpoint() {
        // Arrange
        let pos = Vec2::new(500.0, 400.0);
        let mut walker = Walker {
            pos,
            have_pos: true,
            last_sent: pos,
            last_server: pos,
            ..Default::default()
        };

        // Act
        let (x, y, _) = stand_in_place(&mut walker);

        // Assert
        assert_eq!((x, y), (500, 400));
        assert_eq!(walker.last_sent, pos);
    }
}
