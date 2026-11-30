use super::*;
use crate::MapCoord;

const P: ObstacleClass = ObstacleClass::Passable;
const L: ObstacleClass = ObstacleClass::LowObstacle;
const M: ObstacleClass = ObstacleClass::MapObstacle;

fn center(col: u16, row: u16) -> (u16, u16) {
    (
        col * CELL_WIDTH + CELL_WIDTH / 2,
        row * CELL_HEIGHT + CELL_HEIGHT / 2,
    )
}

fn grid(cols: usize, rows: usize, classes: Vec<ObstacleClass>) -> SourceObstacleGrid {
    SourceObstacleGrid::from_classes(cols, rows, classes).unwrap()
}

fn open(cols: usize, rows: usize) -> SourceObstacleGrid {
    grid(cols, rows, vec![P; cols * rows])
}

fn find(
    grid: &SourceObstacleGrid,
    start: (u16, u16),
    end: (u16, u16),
    mounted: bool,
) -> Option<SourcePath> {
    find_source_path(grid, start, end, mounted, &SourceOccupancy::default())
}

#[test]
fn pathfinder_retains_source_neighbour_and_backtrace_ties() {
    // Arrange
    let grid = open(8, 8);

    // Act
    let path = find(&grid, center(1, 1), center(5, 3), false).unwrap();

    // Assert: the same route the server's SourcePathfinder pins.
    assert_eq!(
        path.waypoints,
        vec![center(2, 2), center(3, 3), center(4, 3), center(5, 3)]
    );
    assert_eq!(path.effective_end, center(5, 3));
    assert!(!path.target_was_blocked);
}

#[test]
fn long_route_returns_the_reachable_first_segment() {
    // Arrange
    let grid = open(1, 1_205);

    // Act
    let first = find(&grid, center(0, 0), center(0, 1_200), false).unwrap();

    // Assert
    assert_eq!(first.waypoints.len(), 1_000);
    assert_eq!(first.waypoints[0], center(0, 1));
    assert_eq!(first.effective_end, center(0, 1_000));
}

#[test]
fn blocked_target_falls_back_to_the_nearest_open_cell() {
    // Arrange
    let mut classes = vec![P; 49];
    classes[5 + 5 * 7] = M;
    let grid = grid(7, 7, classes);

    // Act
    let path = find(&grid, center(1, 1), center(5, 5), false).unwrap();

    // Assert
    assert_eq!(
        path.waypoints,
        vec![center(2, 2), center(3, 3), center(4, 4)]
    );
    assert!(path.target_was_blocked);
}

#[test]
fn disconnected_target_walks_to_the_wall() {
    // Arrange
    let mut classes = vec![P; 35];
    for row in 0..5 {
        classes[3 + row * 7] = M;
    }
    let grid = grid(7, 5, classes);

    // Act
    let path = find(&grid, center(1, 2), center(5, 2), false).unwrap();

    // Assert
    assert_eq!(path.waypoints, vec![center(2, 2)]);
    assert!(!path.target_was_blocked);
}

#[test]
fn low_obstacles_open_only_for_mounted_movers() {
    // Arrange
    let mut classes = vec![P; 35];
    classes[4 + 2 * 7] = L;
    let grid = grid(7, 5, classes);

    // Act
    let walking = find(&grid, center(1, 2), center(4, 2), false).unwrap();
    let mounted = find(&grid, center(1, 2), center(4, 2), true).unwrap();

    // Assert
    assert_eq!(walking.effective_end, center(3, 2));
    assert_eq!(
        mounted.waypoints,
        vec![center(2, 2), center(3, 2), center(4, 2)]
    );
}

#[test]
fn standing_actor_occupancy_blocks_an_on_foot_corridor() {
    // Arrange
    let grid = open(7, 1);
    let mut occupancy = SourceOccupancy::default();
    occupancy.mark(center(3, 0).0, center(3, 0).1);

    // Act
    let path = find_source_path(&grid, center(0, 0), center(6, 0), false, &occupancy).unwrap();

    // Assert
    assert_eq!(path.effective_end, center(2, 0));
}

#[test]
fn occupied_adjacent_target_is_a_source_failure() {
    // Arrange
    let grid = open(5, 1);
    let mut occupancy = SourceOccupancy::default();
    occupancy.mark(center(1, 0).0, center(1, 0).1);

    // Act
    let path = find_source_path(&grid, center(0, 0), center(1, 0), false, &occupancy);

    // Assert
    assert_eq!(path, None);
}

#[test]
fn packed_grid_round_trips_and_rejects_unknown_classes() {
    // Arrange
    let source = grid(3, 2, vec![P, L, M, M, P, L]);

    // Act
    let decoded = SourceObstacleGrid::from_packed(3, 2, &source.pack());
    let invalid = SourceObstacleGrid::from_packed(1, 1, &[0b11]);

    // Assert
    assert_eq!(decoded, Ok(source));
    assert_eq!(invalid, Err(ObstacleGridError::UnknownClass { cell: 0 }));
}

#[test]
fn packed_grid_with_wrong_length_fails_closed() {
    // Arrange
    let packed = [0_u8; 3];

    // Act
    let decoded = SourceObstacleGrid::from_packed(4, 4, &packed);

    // Assert
    assert_eq!(
        decoded,
        Err(ObstacleGridError::Length {
            expected: 4,
            actual: 3
        })
    );
}

#[test]
fn local_response_matches_the_server_reply_shape() {
    // Arrange
    let grid = open(4, 1);

    // Act
    let response = local_path_response(
        &grid,
        center(0, 0),
        center(2, 0),
        false,
        &SourceOccupancy::default(),
    );

    // Assert
    let to = |(x, y): (u16, u16)| MapCoord {
        x: i32::from(x),
        y: i32::from(y),
    };
    assert_eq!(response.request_end, to(center(2, 0)));
    assert_eq!(response.effective_end, to(center(2, 0)));
    assert_eq!(response.waypoints, vec![to(center(1, 0)), to(center(2, 0))]);
}

#[test]
fn zero_length_request_is_the_empty_failure_reply() {
    // Arrange
    let grid = open(2, 1);

    // Act
    let response = local_path_response(
        &grid,
        center(0, 0),
        center(0, 0),
        false,
        &SourceOccupancy::default(),
    );

    // Assert
    assert!(response.waypoints.is_empty());
    assert_eq!(response.effective_end, response.request_end);
}

#[test]
fn points_outside_the_grid_are_blocked() {
    // Arrange
    let grid = open(2, 2);

    // Act
    let outside = grid.is_passable(200, 10, true);
    let inside = grid.is_passable(70, 40, false);

    // Assert
    assert!(!outside);
    assert!(inside);
}
