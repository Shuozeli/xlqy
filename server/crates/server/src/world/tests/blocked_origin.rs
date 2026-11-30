//! KmMapPath::FillDistMap seeds the occupied start even when it is blocked.
//! KmNpc::OnRun checks the next path point, not the starting obstacle cell.
use super::*;
use crate::passability::{LOW_OBST, MAP_OBST};

fn actor(kind: EntityKind, x: u16, y: u16) -> NpcNavigationState {
    NpcNavigationState {
        entity_kind: kind,
        x,
        y,
        direction: 0,
        state: EntityState::Stand,
        speed: 2,
        flying: false,
    }
}

#[test]
fn source_owned_actors_leave_blocked_origin_in_all_eight_directions() {
    for kind in [EntityKind::Pet, EntityKind::Summon] {
        for obstacle in [MAP_OBST, LOW_OBST] {
            for (dc, dr) in [
                (-1, -1),
                (0, -1),
                (1, -1),
                (-1, 0),
                (1, 0),
                (-1, 1),
                (0, 1),
                (1, 1),
            ] {
                // Arrange
                let mut values = vec![0; 36];
                values[2 + 2 * 6] = obstacle;
                let mut map = PassabilityMap::new();
                map.insert_test_map("test", 6, 6, values);
                let mut npc = actor(kind, 160, 80);
                let destination = ((2 + dc) as u16 * 64 + 32, (2 + dr) as u16 * 32 + 16);
                assert!(map
                    .find_source_path("test", npc.x, npc.y, destination.0, destination.1, false)
                    .is_some());
                // Act
                advance_npc_navigation(&mut npc, "test", destination.0, destination.1, &map);
                // Assert
                assert_eq!((npc.x, npc.y), destination, "{kind:?} {obstacle} {dc},{dr}");
                assert!(map.is_passable("test", npc.x, npc.y, false));
                assert_eq!(
                    map.collision_at("test", 160, 80),
                    if obstacle == MAP_OBST {
                        crate::passability::CollisionClass::MapObstacle
                    } else {
                        crate::passability::CollisionClass::LowObstacle
                    }
                );
            }
        }
    }
}

#[test]
fn source_npc_cannot_leave_fully_enclosed_blocked_origin() {
    // Arrange
    let mut map = PassabilityMap::new();
    let mut values = vec![MAP_OBST; 36];
    values[5 + 5 * 6] = 0;
    map.insert_test_map("test", 6, 6, values);
    let mut pet = actor(EntityKind::Pet, 160, 80);
    // Act
    advance_npc_navigation(&mut pet, "test", 352, 176, &map);
    // Assert
    assert_eq!((pet.x, pet.y), (160, 80));
    assert_eq!(pet.state, EntityState::Stand);
}

#[test]
fn source_owned_actor_escapes_a_blocked_origin_through_a_diagonal_corner() {
    for kind in [EntityKind::Pet, EntityKind::Summon] {
        // Arrange: only the diagonal neighbour is open. On the last 40 ms
        // step, integer division temporarily names the blocked orthogonal cell
        // even though the selected client is following the diagonal node.
        let mut values = vec![0; 36];
        values[2 + 2 * 6] = MAP_OBST;
        values[3 + 2 * 6] = MAP_OBST;
        values[2 + 1 * 6] = MAP_OBST;
        let mut map = PassabilityMap::new();
        map.insert_test_map("test", 6, 6, values);
        let mut npc = actor(kind, 160, 80);
        let destination = (224, 48);
        assert!(map
            .find_source_path("test", npc.x, npc.y, destination.0, destination.1, false)
            .is_some());

        // Act
        advance_npc_navigation(&mut npc, "test", destination.0, destination.1, &map);

        // Assert
        assert_eq!((npc.x, npc.y), destination, "{kind:?}");
        assert!(map.is_passable("test", npc.x, npc.y, false));
    }
}

#[test]
fn source_npc_does_not_cross_a_second_wall_after_leaving_origin() {
    // Arrange
    let mut map = PassabilityMap::new();
    let mut values = vec![MAP_OBST; 36];
    values[3 + 2 * 6] = 0;
    values[5 + 2 * 6] = 0;
    map.insert_test_map("test", 6, 6, values);
    let mut pet = actor(EntityKind::Pet, 160, 80);
    // Act
    advance_npc_navigation(&mut pet, "test", 352, 80, &map);
    // Assert
    assert_eq!((pet.x, pet.y), (224, 80));
}

#[test]
fn player_movement_still_rejects_blocked_origin() {
    // Arrange
    let mut map = PassabilityMap::new();
    let mut values = vec![0; 36];
    values[2 + 2 * 6] = MAP_OBST;
    map.insert_test_map("test", 6, 6, values);
    // Act
    let moved = crate::passability::validate_move(&map, "test", 160, 80, 224, 80, 128, 64, false);
    // Assert
    assert_eq!(moved, (160, 80, false));
    assert!(!map.is_segment_passable("test", 160, 80, 224, 80, false));
}

#[test]
fn blocked_origin_exception_rejects_invalid_steps_and_unknown_maps() {
    for (name, start, next, waypoint) in [
        ("test", (160, 80), (224, 80), (352, 80)), // Nonadjacent exit.
        ("test", (160, 80), (228, 80), (224, 80)), // Overshoot.
        ("test", (160, 80), (156, 80), (224, 80)), // Away from the path.
        ("test", (160, 80), (160, 84), (160, 112)), // Blocked waypoint.
        ("test", (384, 80), (380, 80), (352, 80)), // Outside the grid.
        ("unknown", (160, 80), (164, 80), (224, 80)),
    ] {
        // Arrange
        let mut map = PassabilityMap::new();
        let mut values = vec![0; 36];
        values[2 + 2 * 6] = MAP_OBST;
        values[2 + 3 * 6] = MAP_OBST;
        map.insert_test_map("test", 6, 6, values);
        // Act
        let accepted = map.is_source_route_step_passable(name, start, next, waypoint, false);
        // Assert
        assert!(!accepted, "{name} {start:?} {next:?} {waypoint:?}");
    }
}

#[test]
fn blocked_origin_escape_starts_with_normal_small_steps_not_a_teleport() {
    for next in [(164, 80), (192, 80), (224, 80)] {
        // Arrange
        let mut map = PassabilityMap::new();
        let mut values = vec![0; 36];
        values[2 + 2 * 6] = MAP_OBST;
        map.insert_test_map("test", 6, 6, values);
        // Act
        let accepted = map.is_source_route_step_passable("test", (160, 80), next, (224, 80), false);
        // Assert
        assert!(accepted);
        assert!(!map.is_segment_passable("test", 160, 80, next.0, next.1, false));
    }
}
