//! Client-side FindPath: a click is routed and walked in the same frame.

use bevy::prelude::*;
use xlqy_core::navigation::source_path::{ObstacleClass, SourceObstacleGrid, SourceOccupancy};
use xlqy_core::{Entity as WorldEntity, MapCoord, WorldSnapshot};

use super::local_route::{local_reply, occupancy, RouteRequest};
use crate::{Actions, MapGrid, QueuedAction, RenderTimeline, Walker};

const MAP: &str = "test-map";

fn centre(col: u16, row: u16) -> Vec2 {
    Vec2::new(f32::from(col * 64 + 32), f32::from(row * 32 + 16))
}

/// A 6x3 grid with a wall at column 2, rows 0..=1 (open at row 2).
fn walled_grid() -> MapGrid {
    let mut classes = vec![ObstacleClass::Passable; 18];
    classes[2] = ObstacleClass::MapObstacle;
    classes[2 + 6] = ObstacleClass::MapObstacle;
    MapGrid {
        loaded_for: MAP.into(),
        cell_w: 64.0,
        cell_h: 32.0,
        obstacles: SourceObstacleGrid::from_classes(6, 3, classes),
        ..Default::default()
    }
}

fn request(start: Vec2, end: Vec2) -> RouteRequest {
    RouteRequest {
        map: MAP.into(),
        start,
        end,
        mounted: false,
    }
}

fn walker_at(pos: Vec2) -> Walker {
    Walker::from(xlqy_movement::Walker {
        pos,
        have_pos: true,
        last_sent: pos,
        last_server: pos,
        last_map: MAP.into(),
        ..Default::default()
    })
}

#[test]
fn local_reply_routes_around_the_static_wall() {
    // Arrange
    let grid = walled_grid();

    // Act
    let reply = local_reply(
        &grid,
        &request(centre(0, 0), centre(4, 0)),
        &SourceOccupancy::default(),
    )
    .unwrap();

    // Assert: the route passes the wall's open row and ends at the target.
    let to = |point: Vec2| MapCoord {
        x: point.x as i32,
        y: point.y as i32,
    };
    assert_eq!(reply.request_end, to(centre(4, 0)));
    assert_eq!(reply.effective_end, to(centre(4, 0)));
    assert!(reply.waypoints.contains(&to(centre(2, 2))));
}

#[test]
fn map_without_a_grid_has_no_local_reply() {
    // Arrange
    let grid = MapGrid {
        loaded_for: MAP.into(),
        ..Default::default()
    };

    // Act
    let reply = local_reply(
        &grid,
        &request(centre(0, 0), centre(4, 0)),
        &SourceOccupancy::default(),
    );

    // Assert
    assert_eq!(reply, None);
}

#[test]
fn grid_of_another_map_has_no_local_reply() {
    // Arrange
    let mut grid = walled_grid();
    grid.loaded_for = "other-map".into();

    // Act
    let reply = local_reply(
        &grid,
        &request(centre(0, 0), centre(4, 0)),
        &SourceOccupancy::default(),
    );

    // Assert
    assert_eq!(reply, None);
}

#[test]
fn ground_click_resolves_the_route_without_waiting_for_the_server() {
    // Arrange
    let grid = walled_grid();
    let mut walker = walker_at(centre(0, 0));
    crate::request_walk_path(&mut walker, centre(4, 0));

    // Act
    super::resolve_route(&mut walker, &grid);

    // Assert
    assert!(walker.route_request.is_none());
    assert!(!walker.path_waiting);
    assert!(walker.target.is_some());
    assert!(!walker.waypoints.is_empty());
}

#[test]
fn first_step_is_taken_in_the_click_frame() {
    // Arrange
    let start = centre(0, 0);
    let mut walker = walker_at(start);
    crate::request_walk_path(&mut walker, centre(4, 0));
    let mut timeline = RenderTimeline::new(true);
    timeline.delta = std::time::Duration::from_millis(40);
    let mut app = App::new();
    app.insert_resource(timeline)
        .insert_resource(walker)
        .insert_resource(walled_grid())
        .init_resource::<Actions>()
        .add_systems(Update, crate::walk_system);

    // Act: one frame after the click.
    app.update();

    // Assert: the Run started and the walker left its start point.
    let walker = app.world().resource::<Walker>();
    assert!(walker.run_active);
    assert!(walker.moving);
    assert_ne!(walker.pos, start);
}

#[test]
fn standing_actors_occupy_cells_and_runners_do_not() {
    // Arrange
    let actor = |kind: &str, state: i64, x: i64| WorldEntity {
        kind: kind.into(),
        state,
        x,
        y: 16,
        ..Default::default()
    };
    let world = WorldSnapshot {
        entities: vec![
            actor("npc", 1, 96),
            actor("player", 2, 160),
            actor("item", 1, 224),
        ],
        ..Default::default()
    };

    // Act
    let cells = occupancy(&world);

    // Assert
    assert!(cells.contains_cell(1, 0));
    assert!(!cells.contains_cell(2, 0));
    assert!(!cells.contains_cell(3, 0));
}

#[test]
fn mounted_route_ignores_actor_occupancy() {
    // Arrange: an NPC stands in the only open corridor cell.
    let grid = walled_grid();
    let mut occupied = SourceOccupancy::default();
    occupied.mark(centre(2, 2).x as u16, centre(2, 2).y as u16);
    let mut mounted = request(centre(0, 0), centre(4, 0));
    mounted.mounted = true;

    // Act
    let walking = local_reply(&grid, &request(centre(0, 0), centre(4, 0)), &occupied).unwrap();
    let riding = local_reply(&grid, &mounted, &occupied).unwrap();

    // Assert
    assert_ne!(walking.effective_end, riding.effective_end);
    assert_eq!(riding.effective_end.x, centre(4, 0).x as i32);
}

#[test]
fn an_attack_whose_route_is_refused_swings_from_where_the_actor_stands() {
    // Arrange: the monster stands at dx 63, dy 40 in the diagonal cell (1, 1),
    // which FindPath refuses (its nearest reachable end is the start cell).
    // Source KmNpc::DoRun then calls DoWithObject -> AttackObject at once.
    let mut grid = walled_grid();
    let mut classes = vec![ObstacleClass::Passable; 18];
    classes[1 + 6] = ObstacleClass::MapObstacle;
    grid.obstacles = SourceObstacleGrid::from_classes(6, 3, classes);
    let start = centre(0, 0);
    let monster = start + Vec2::new(63.0, 40.0);
    let mut walker = walker_at(start);
    let mut actions = Actions::default();
    crate::movement_sync::interact_or_request_approach(
        &mut walker,
        &mut actions,
        "attack",
        "entity/npc/ant",
        monster,
    );
    let mut timeline = RenderTimeline::new(true);
    timeline.delta = std::time::Duration::from_millis(40);
    let mut app = App::new();
    app.insert_resource(timeline)
        .insert_resource(walker)
        .insert_resource(grid)
        .insert_resource(actions)
        .add_systems(Update, crate::walk_system);

    // Act
    app.update();

    // Assert
    assert!(matches!(
        app.world().resource::<Actions>().0.as_slice(),
        [QueuedAction::Routed(action, id, 0)] if action == "attack" && id == "entity/npc/ant"
    ));
    let walker = app.world().resource::<Walker>();
    assert!(walker.pending.is_none());
    assert!(!walker.pending_unrouted);
}

#[test]
fn an_attack_route_that_ends_outside_the_strict_box_swings_from_its_end() {
    // Arrange: the monster's cell (4, 0) and its neighbour (3, 0) are
    // blocked, so FindPath ends at the nearest reachable centre (2, 0),
    // dx 128: outside the strict box, inside the server's hit rectangle. The
    // source AI's next DoRun finds nothing closer and DoWithObject swings.
    let mut classes = vec![ObstacleClass::Passable; 18];
    classes[3] = ObstacleClass::MapObstacle;
    classes[4] = ObstacleClass::MapObstacle;
    let grid = MapGrid {
        loaded_for: MAP.into(),
        cell_w: 64.0,
        cell_h: 32.0,
        obstacles: SourceObstacleGrid::from_classes(6, 3, classes),
        ..Default::default()
    };
    let mut walker = walker_at(centre(0, 0));
    let mut actions = Actions::default();
    crate::movement_sync::interact_or_request_approach(
        &mut walker,
        &mut actions,
        "attack",
        "entity/npc/boar",
        centre(4, 0),
    );
    let mut timeline = RenderTimeline::new(true);
    timeline.delta = std::time::Duration::from_millis(40);
    let mut app = App::new();
    app.insert_resource(timeline)
        .insert_resource(walker)
        .insert_resource(grid)
        .insert_resource(actions)
        .add_systems(Update, crate::walk_system);

    // Act
    for _ in 0..200 {
        app.update();
        if !app.world().resource::<Actions>().0.is_empty() {
            break;
        }
    }

    // Assert
    assert!(matches!(
        app.world().resource::<Actions>().0.as_slice(),
        [QueuedAction::Routed(action, id, 0)] if action == "attack" && id == "entity/npc/boar"
    ));
    assert_eq!(app.world().resource::<Walker>().pos, centre(2, 0));
}

#[test]
fn an_in_range_attack_while_fainted_stays_pending_for_the_release() {
    // Arrange: 眩晕 refuses DoAttack, but the source keeps m_Object.
    let mut walker = walker_at(centre(0, 0));
    walker.control.observe(
        xlqy_core::ControlTimers {
            faint_seconds: 2,
            ..Default::default()
        },
        0.0,
    );
    let mut actions = Actions::default();

    // Act
    crate::movement_sync::interact_or_request_approach(
        &mut walker,
        &mut actions,
        "attack",
        "entity/npc/corpse-walker",
        centre(0, 0) + Vec2::new(0.0, 24.0),
    );

    // Assert
    assert!(actions.0.is_empty());
    assert_eq!(
        walker.pending,
        Some(("attack".into(), "entity/npc/corpse-walker".into(), 0))
    );
}

#[test]
fn an_in_range_attack_while_immune_stays_pending_for_the_release() {
    // Arrange: 免疫 refuses DoAttack like 眩晕, and the source keeps m_Object.
    let mut walker = walker_at(centre(0, 0));
    walker.control.observe(
        xlqy_core::ControlTimers {
            immunity_seconds: 2,
            ..Default::default()
        },
        0.0,
    );
    let mut actions = Actions::default();

    // Act
    crate::movement_sync::interact_or_request_approach(
        &mut walker,
        &mut actions,
        "attack",
        "entity/npc/corpse-walker",
        centre(0, 0) + Vec2::new(0.0, 24.0),
    );

    // Assert
    assert!(actions.0.is_empty());
    assert_eq!(
        walker.pending,
        Some(("attack".into(), "entity/npc/corpse-walker".into(), 0))
    );
}
