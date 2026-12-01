//! Server validation of the owner's locally routed Run
//! (`xlqy_movement::apply_move_result`), sent over this client's socket.

use super::transport::send_packets;
use super::Walker;

/// Apply one `MoveResult` checkpoint at source point (`x`, `y`).
pub(crate) fn apply_move_result(walker: &mut Walker, point: (u16, u16), accepted: bool) {
    let mut out = Vec::new();
    xlqy_movement::apply_move_result(walker, point, accepted, &mut out);
    send_packets(out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::Vec2;

    #[test]
    fn rejected_local_route_snaps_back_and_stands() {
        // Arrange: running a locally found route the server refused.
        let mut walker = Walker::from(xlqy_movement::Walker {
            pos: Vec2::new(300.0, 100.0),
            target: Some(Vec2::new(352.0, 112.0)),
            waypoints: vec![Vec2::new(416.0, 112.0)],
            route_destination: Some(Vec2::new(416.0, 112.0)),
            run_active: true,
            moving: true,
            ..Default::default()
        });

        // Act
        apply_move_result(&mut walker, (288, 96), false);

        // Assert
        assert_eq!(walker.pos, Vec2::new(288.0, 96.0));
        assert_eq!(walker.target, None);
        assert!(walker.waypoints.is_empty());
        assert!(!walker.run_active);
        assert!(!walker.moving);
    }

    #[test]
    fn accepted_checkpoint_only_advances_the_leash() {
        // Arrange
        let mut walker = Walker::from(xlqy_movement::Walker {
            pos: Vec2::new(300.0, 100.0),
            target: Some(Vec2::new(352.0, 112.0)),
            run_active: true,
            ..Default::default()
        });

        // Act
        apply_move_result(&mut walker, (296, 98), true);

        // Assert
        assert_eq!(walker.last_server, Vec2::new(296.0, 98.0));
        assert_eq!(walker.pos, Vec2::new(300.0, 100.0));
        assert!(walker.run_active);
    }
}
