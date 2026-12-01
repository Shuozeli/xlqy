//! Source Run packet lifecycle: waypoint checkpoints and DoStand
//! (`xlqy_movement`), sent over this client's game socket.

use super::transport::send_packets;
use super::Walker;

/// Source `DoStand` from a command (停止, disengage, an appearance action).
/// Returns the Stand's source position and facing.
pub(crate) fn stand_in_place(walker: &mut Walker) -> (u16, u16, u8) {
    let mut out = Vec::new();
    let stand = xlqy_movement::stand_in_place(walker, &mut out);
    send_packets(out);
    stand
}

#[cfg(test)]
pub(crate) fn finish_source_run(walker: &mut Walker) {
    let mut out = Vec::new();
    xlqy_movement::finish_source_run(walker, &mut out);
    send_packets(out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::Vec2;

    /// Five 40 ms foot ticks into a cell from the Run start the server holds
    /// (the 0.8.9 prologue chapter 4 stall: predicted 21224,13096 against
    /// confirmed 21184,13076).
    fn running_between_waypoints() -> Walker {
        let start = Vec2::new(21_184.0, 13_076.0);
        Walker::from(xlqy_movement::Walker {
            pos: Vec2::new(21_224.0, 13_096.0),
            have_pos: true,
            target: Some(Vec2::new(21_248.0, 13_108.0)),
            last_sent: start,
            last_server: start,
            run_active: true,
            moving: true,
            ..Default::default()
        })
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
        let mut walker = Walker::from(xlqy_movement::Walker {
            pos,
            have_pos: true,
            last_sent: pos,
            last_server: pos,
            ..Default::default()
        });

        // Act
        let (x, y, _) = stand_in_place(&mut walker);

        // Assert
        assert_eq!((x, y), (500, 400));
        assert_eq!(walker.last_sent, pos);
    }
}
