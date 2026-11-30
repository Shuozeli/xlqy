use super::*;
use crate::passability::{PassabilityMap, MAP_OBST};
use xlqy3_shared::models::{EntityKind, EntityState};

fn scene(kind: EntityKind) -> (NpcNavigationState, PassabilityMap) {
    let actor = NpcNavigationState {
        entity_kind: kind,
        x: 160,
        y: 80,
        direction: 0,
        state: EntityState::Stand,
        speed: 2,
        flying: false,
    };
    let mut map = PassabilityMap::new();
    map.insert_test_map("test", 8, 8, vec![0; 64]);
    (actor, map)
}

#[test]
fn start_preserves_position_and_enters_running_before_any_elapsed_frame() {
    for kind in [EntityKind::Enemy, EntityKind::Pet, EntityKind::Summon] {
        // Arrange
        let (mut actor, map) = scene(kind);
        // Act
        let route = NpcNavigationRoute::start(&mut actor, "test", (224, 80), &map);
        // Assert
        assert!(route.is_some());
        assert_eq!((actor.x, actor.y), (160, 80));
        assert_eq!(actor.state, EntityState::Run);
    }
}

#[test]
fn one_frame_never_advances_an_entire_one_second_slice() {
    // Arrange
    let (mut actor, map) = scene(EntityKind::Pet);
    let mut route = NpcNavigationRoute::start(&mut actor, "test", (224, 80), &map).unwrap();
    // Act
    let frame = route.advance_frame(&mut actor, "test", &map);
    // Assert
    assert_eq!(frame, NavigationFrame::Moved);
    assert_eq!((actor.x, actor.y), (164, 80));
    assert_eq!(actor.state, EntityState::Run);
}

#[test]
fn short_route_stays_running_until_arrival_is_processed_on_the_following_frame() {
    // Arrange
    let (mut actor, map) = scene(EntityKind::Summon);
    let mut route = NpcNavigationRoute::start(&mut actor, "test", (224, 80), &map).unwrap();
    // Act
    let frames: Vec<_> = (0..17)
        .map(|_| {
            let event = route.advance_frame(&mut actor, "test", &map);
            (event, actor)
        })
        .collect();
    // Assert
    for (index, (event, state)) in frames[..16].iter().enumerate() {
        assert_eq!(*event, NavigationFrame::Moved);
        assert_eq!(state.x, 160 + (index as u16 + 1) * 4);
        assert_eq!(state.state, EntityState::Run);
    }
    assert_eq!(frames[16].0, NavigationFrame::Arrived);
    assert_eq!(frames[16].1.state, EntityState::Stand);
    assert_eq!(frames[16].1.x, 224);
}

#[test]
fn retained_route_turns_at_waypoints_without_cutting_a_wall() {
    // Arrange
    let (mut actor, mut map) = scene(EntityKind::Enemy);
    let mut cells = vec![0; 64];
    cells[2 * 8 + 3] = MAP_OBST;
    map.insert_test_map("test", 8, 8, cells);
    let mut route = NpcNavigationRoute::start(&mut actor, "test", (288, 80), &map).unwrap();
    let mut trace = vec![actor];
    // Act
    for _ in 0..100 {
        let result = route.advance_frame(&mut actor, "test", &map);
        trace.push(actor);
        if result != NavigationFrame::Moved {
            break;
        }
    }
    // Assert
    assert_eq!((actor.x, actor.y), (288, 80));
    assert_eq!(actor.state, EntityState::Stand);
    assert!(trace.iter().any(|step| step.y != 80));
    assert!(trace
        .windows(2)
        .any(|steps| steps[0].direction != steps[1].direction));
    for steps in trace.windows(2) {
        // Source motion can touch a grid vertex, but never a wall interior.
        let next = steps[1];
        assert!(
            map.is_passable("test", next.x, next.y, false)
                || (next.x % 64 == 0 && next.y % 32 == 0)
        );
        assert!(map.is_passable(
            "test",
            (steps[0].x + next.x) / 2,
            (steps[0].y + next.y) / 2,
            false
        ));
        assert!(steps[0].x.abs_diff(steps[1].x) <= 4);
        assert!(steps[0].y.abs_diff(steps[1].y) <= 2);
    }
}

#[test]
fn changed_actor_invalidates_old_route_without_overwriting_new_authority() {
    for case in 0..8 {
        // Arrange
        let (mut actor, map) = scene(EntityKind::Pet);
        let mut route = NpcNavigationRoute::start(&mut actor, "test", (224, 80), &map).unwrap();
        match case {
            0 => actor.state = EntityState::Dead,
            1 => actor.state = EntityState::Attack,
            2 => actor.x = 320,
            3 => actor.speed = 0,
            4 => actor.flying = true,
            5 => actor.entity_kind = EntityKind::Player,
            6 => actor.direction = (actor.direction + 1) % 8,
            _ => actor.y = 160,
        }
        let authoritative = actor;
        // Act
        let result = route.advance_frame(&mut actor, "test", &map);
        // Assert
        assert_eq!(result, NavigationFrame::Interrupted);
        assert_eq!(actor, authoritative);
    }
}

#[test]
fn map_change_cancels_old_route_without_mutation() {
    // Arrange
    let (mut actor, map) = scene(EntityKind::Pet);
    let mut route = NpcNavigationRoute::start(&mut actor, "test", (224, 80), &map).unwrap();
    let before = actor;
    // Act
    let result = route.advance_frame(&mut actor, "other", &map);
    // Assert
    assert_eq!(result, NavigationFrame::Interrupted);
    assert_eq!(actor, before);
}

#[test]
fn wall_added_between_frames_stops_before_entering_it() {
    // Arrange
    let (mut actor, mut map) = scene(EntityKind::Pet);
    let mut route = NpcNavigationRoute::start(&mut actor, "test", (224, 80), &map).unwrap();
    let mut cells = vec![0; 64];
    cells[2 * 8 + 3] = MAP_OBST;
    map.insert_test_map("test", 8, 8, cells);
    // Act
    let result = route.advance_frame(&mut actor, "test", &map);
    // Assert
    assert_eq!(result, NavigationFrame::Blocked);
    assert_eq!((actor.x, actor.y), (160, 80));
    assert_eq!(actor.state, EntityState::Stand);
}

#[test]
fn finished_route_is_terminal_and_cannot_reanimate_a_dead_actor() {
    // Arrange
    let (mut actor, map) = scene(EntityKind::Pet);
    let mut route = NpcNavigationRoute::start(&mut actor, "test", (224, 80), &map).unwrap();
    for _ in 0..17 {
        route.advance_frame(&mut actor, "test", &map);
    }
    actor.state = EntityState::Dead;
    let before = actor;
    // Act
    let result = route.advance_frame(&mut actor, "test", &map);
    // Assert
    assert_eq!(result, NavigationFrame::Arrived);
    assert_eq!(actor, before);
}

#[test]
fn unsupported_dead_or_stationary_actors_never_start_a_route() {
    for case in 0..4 {
        // Arrange
        let (mut actor, map) = scene(EntityKind::Pet);
        match case {
            0 => actor.state = EntityState::Dead,
            1 => actor.speed = 0,
            2 => actor.entity_kind = EntityKind::Player,
            _ => actor.entity_kind = EntityKind::FriendlyNpc,
        }
        let before = actor;
        // Act
        let result = NpcNavigationRoute::start(&mut actor, "test", (224, 80), &map);
        // Assert
        assert!(result.is_none());
        assert_eq!(actor, before);
    }
}

#[test]
fn corner_contact_is_server_route_only_and_rejects_skewed_steps_or_invalid_nodes() {
    for (next, waypoint, accepted) in [
        ((192, 64), (224, 48), true),
        ((192, 64), (224, 40), false), // Not collinear.
        ((192, 64), (256, 32), false), // Nonadjacent route endpoint.
        ((196, 64), (224, 48), false), // Not a source speed*2 / speed step.
        ((228, 46), (224, 48), false), // Overshoot.
        ((192, 64), (224, 80), false), // Blocked waypoint.
    ] {
        // Arrange
        let (_, mut map) = scene(EntityKind::Pet);
        let mut cells = vec![0; 64];
        cells[2 * 8 + 3] = MAP_OBST;
        map.insert_test_map("test", 8, 8, cells);
        // Act
        let actual = map.is_source_route_step_passable("test", (188, 66), next, waypoint, false);
        // Assert
        assert_eq!(actual, accepted, "{next:?} -> {waypoint:?}");
        assert!(
            !map.is_segment_passable("test", 188, 66, 192, 64, false),
            "player's strict cell validation stays unchanged"
        );
    }
}

#[test]
fn corner_contact_has_a_valid_small_step_continuation() {
    // Arrange
    let (_, mut map) = scene(EntityKind::Pet);
    let mut cells = vec![0; 64];
    cells[2 * 8 + 3] = MAP_OBST;
    map.insert_test_map("test", 8, 8, cells);
    // Act
    let accepted =
        map.is_source_route_step_passable("test", (192, 64), (196, 62), (224, 48), false);
    // Assert
    assert!(accepted);
    assert!(map.is_passable("test", 196, 62, false));
}
