use super::*;
use crate::passability::PassabilityMap;
use xlqy3_shared::models::{EntityKind, EntityState};

fn scene(destination: (u16, u16)) -> (NpcNavigationState, NpcNavigationRoute, PassabilityMap) {
    let mut actor = NpcNavigationState {
        entity_kind: EntityKind::Pet,
        x: 160,
        y: 80,
        direction: 0,
        state: EntityState::Stand,
        speed: 2,
        flying: false,
    };
    let mut terrain = PassabilityMap::new();
    terrain.insert_test_map("map", 8, 8, vec![0; 64]);
    let route = NpcNavigationRoute::start(&mut actor, "map", destination, &terrain).unwrap();
    (actor, route, terrain)
}

fn step(
    actor: &mut NpcNavigationState,
    route: &mut NpcNavigationRoute,
    terrain: &PassabilityMap,
    frames: usize,
) {
    for _ in 0..frames {
        assert_eq!(
            route.advance_frame(actor, "map", terrain),
            NavigationFrame::Moved
        );
    }
}

#[test]
fn retarget_waits_for_waypoint_then_turns_and_moves_in_that_activation() {
    // Arrange
    let (mut actor, mut route, terrain) = scene((416, 80));
    step(&mut actor, &mut route, &terrain, 1);
    let before = actor;
    let old_path = route.waypoints.clone();
    // Act
    let accepted = route.defer_destination(&actor, "map", (224, 176));
    // Assert
    assert!(accepted);
    assert_eq!(actor, before);
    assert_eq!(route.waypoints, old_path);
    step(&mut actor, &mut route, &terrain, 15);
    assert_eq!(
        (actor.x, actor.y, actor.direction, route.revision),
        (224, 80, 6, 0)
    );
    step(&mut actor, &mut route, &terrain, 1);
    assert_eq!(
        (actor.x, actor.y, actor.direction, route.revision),
        (224, 82, 0, 1)
    );
    assert_eq!(route.waypoints.last(), Some(&(224, 176)));
}

#[test]
fn final_old_waypoint_stops_before_considering_new_destination() {
    // Arrange
    let (mut actor, mut route, terrain) = scene((224, 80));
    assert!(route.defer_destination(&actor, "map", (352, 176)));
    step(&mut actor, &mut route, &terrain, 16);
    // Act
    let result = route.advance_frame(&mut actor, "map", &terrain);
    // Assert
    assert_eq!(result, NavigationFrame::Arrived);
    assert_eq!(
        (actor.x, actor.y, actor.state, route.revision),
        (224, 80, EntityState::Stand, 0)
    );
}

#[test]
fn last_request_wins_and_requesting_original_destination_cancels_the_pending_turn() {
    for (destination, expected_revision) in [((160, 176), 1), ((416, 80), 0)] {
        // Arrange
        let (mut actor, mut route, terrain) = scene((416, 80));
        assert!(route.defer_destination(&actor, "map", (224, 176)));
        assert!(route.defer_destination(&actor, "map", destination));
        // Act
        step(&mut actor, &mut route, &terrain, 17);
        // Assert
        assert_eq!(route.revision, expected_revision);
        assert_eq!(route.requested_destination, destination);
    }
}

#[test]
fn failed_replan_stops_at_waypoint_without_guessing_or_teleporting() {
    for destination in [(65535, 65535), (224, 80)] {
        // Arrange
        let (mut actor, mut route, terrain) = scene((416, 80));
        assert!(route.defer_destination(&actor, "map", destination));
        step(&mut actor, &mut route, &terrain, 16);
        // Act
        let result = route.advance_frame(&mut actor, "map", &terrain);
        // Assert
        assert_eq!(result, NavigationFrame::Blocked);
        assert_eq!(
            (actor.x, actor.y, actor.state),
            (224, 80, EntityState::Stand)
        );
        assert_eq!(route.revision, 0);
    }
}

#[test]
fn retarget_rejects_different_map_external_action_and_terminal_route() {
    for case in 0..3 {
        // Arrange
        let (mut actor, mut route, terrain) = scene((224, 80));
        let map = if case == 0 { "other" } else { "map" };
        if case == 1 {
            actor.state = EntityState::Attack;
        }
        if case == 2 {
            step(&mut actor, &mut route, &terrain, 16);
            assert_eq!(
                route.advance_frame(&mut actor, "map", &terrain),
                NavigationFrame::Arrived
            );
        }
        let before = actor;
        // Act
        let accepted = route.defer_destination(&actor, map, (224, 176));
        // Assert
        assert!(!accepted);
        assert_eq!(actor, before);
        assert!(route.pending_destination.is_none());
    }
}

#[test]
fn source_obstacle_checks_precede_the_pending_destination_change() {
    for (column, obstacle, flying) in [
        (3, crate::passability::MAP_OBST, false),
        (4, crate::passability::MAP_OBST, false),
        (4, crate::passability::LOW_OBST, true),
    ] {
        // Arrange
        let (mut actor, mut route, mut terrain) = scene((288, 80));
        actor.flying = flying;
        route.expected.flying = flying;
        assert!(route.defer_destination(&actor, "map", (224, 176)));
        step(&mut actor, &mut route, &terrain, 16);
        let mut cells = vec![0; 64];
        cells[2 * 8 + column] = obstacle;
        terrain.insert_test_map("map", 8, 8, cells);
        // Act
        let result = route.advance_frame(&mut actor, "map", &terrain);
        // Assert
        assert_eq!(result, NavigationFrame::Blocked);
        assert_eq!(
            (actor.x, actor.y, actor.state),
            (224, 80, EntityState::Stand)
        );
        assert_eq!(route.revision, 0);
    }
}
