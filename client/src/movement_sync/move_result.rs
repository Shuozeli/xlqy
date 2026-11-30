//! Server validation of the owner's locally routed Run.
//!
//! Routes are found on the client; the server checks every Run and
//! checkpoint against its own grid. An accepted result advances the
//! confirmation leash; a rejection is the reconcile point that corrects any
//! local route the server would not allow.

use bevy::prelude::*;

use super::Walker;
use crate::net;

/// Apply one `MoveResult` checkpoint at source point (`x`, `y`).
pub(crate) fn apply_move_result(walker: &mut Walker, (x, y): (u16, u16), accepted: bool) {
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
        let direction = xlqy_core::source_direction_from_vector(walker.facing.x, walker.facing.y);
        net::send_stand(x, y, direction);
    }
    walker.have_pos = true;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejected_local_route_snaps_back_and_stands() {
        // Arrange: running a locally found route the server refused.
        let mut walker = Walker {
            pos: Vec2::new(300.0, 100.0),
            target: Some(Vec2::new(352.0, 112.0)),
            waypoints: vec![Vec2::new(416.0, 112.0)],
            route_destination: Some(Vec2::new(416.0, 112.0)),
            run_active: true,
            moving: true,
            ..Default::default()
        };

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
        let mut walker = Walker {
            pos: Vec2::new(300.0, 100.0),
            target: Some(Vec2::new(352.0, 112.0)),
            run_active: true,
            ..Default::default()
        };

        // Act
        apply_move_result(&mut walker, (296, 98), true);

        // Assert
        assert_eq!(walker.last_server, Vec2::new(296.0, 98.0));
        assert_eq!(walker.pos, Vec2::new(300.0, 100.0));
        assert!(walker.run_active);
    }
}
