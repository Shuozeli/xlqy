use super::*;

fn placement(name: &str, behavior: MapNpcBehavior) -> MapNpcPlacement {
    MapNpcPlacement {
        name: name.into(),
        x: 100,
        y: 200,
        behavior,
    }
}

fn resource(blocked: &[(i32, i32)]) -> MapResource {
    MapResource {
        map: "苏州".into(),
        cell_width: 64.0,
        cell_height: 32.0,
        blocked: blocked.iter().map(|&(x, y)| MapCoord { x, y }).collect(),
        npc_placements: vec![
            placement("酒楼伙计", MapNpcBehavior::Friendly),
            placement("野狼", MapNpcBehavior::ActiveEnemy),
            placement("酒楼伙计", MapNpcBehavior::Friendly),
            placement("药店老板", MapNpcBehavior::Friendly),
        ],
        tile_names: vec!["0001_f000".into()],
        tile_indices: vec![1; 64],
        ..Default::default()
    }
}

#[test]
fn digest_keeps_the_obstacle_cells_as_bits() {
    // Arrange
    let full = resource(&[(0, 0), (9, 2), (3, 1)]);

    // Act
    let digest = MapNavDigest::from_resource(&full).unwrap();

    // Assert
    assert_eq!((digest.columns, digest.rows), (10, 3));
    assert_eq!(digest.blocked_bits.len(), 4);
    assert!(digest.is_well_formed());
    for x in -1..12 {
        for y in -1..4 {
            let listed = full.blocked.iter().any(|c| c.x == x && c.y == y);
            assert_eq!(digest.is_blocked_cell(x, y), listed, "cell {x},{y}");
        }
    }
}

#[test]
fn digest_answers_world_points_like_the_full_grid() {
    // Arrange
    let digest = MapNavDigest::from_resource(&resource(&[(2, 3)])).unwrap();

    // Act
    let inside = digest.is_blocked((2.0 * 64.0 + 1.0, 3.0 * 32.0 + 31.0));
    let next = digest.is_blocked((3.0 * 64.0, 3.0 * 32.0));
    let negative = digest.is_blocked((-5.0, -5.0));

    // Assert
    assert!(inside);
    assert!(!next && !negative);
}

#[test]
fn digest_keeps_friendly_placements_first_per_name() {
    // Arrange
    let full = resource(&[]);

    // Act
    let digest = MapNavDigest::from_resource(&full).unwrap();

    // Assert
    let names: Vec<_> = digest.npc_placements.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["酒楼伙计", "药店老板"]);
    assert_eq!((digest.columns, digest.rows), (0, 0));
    assert!(digest.blocked_bits.is_empty() && !digest.is_blocked((1.0, 1.0)));
}

#[test]
fn negative_cells_and_zero_cell_size_fail_closed() {
    // Arrange
    let negative = resource(&[(-1, 0)]);
    let mut flat = MapNavDigest::from_resource(&resource(&[(0, 0)])).unwrap();
    flat.cell_width = 0.0;

    // Act
    let refused = MapNavDigest::from_resource(&negative);

    // Assert
    assert_eq!(
        refused,
        Err(NavDigestError::NegativeCell(MapCoord { x: -1, y: 0 }))
    );
    assert!(!flat.is_blocked((1.0, 1.0)));
}

#[test]
fn oversized_grids_and_short_bit_vectors_are_rejected() {
    // Arrange
    let huge = resource(&[(1 << 13, 1 << 12)]);
    let mut short = MapNavDigest::from_resource(&resource(&[(7, 7)])).unwrap();
    short.blocked_bits.pop();

    // Act
    let refused = MapNavDigest::from_resource(&huge);

    // Assert
    assert!(matches!(refused, Err(NavDigestError::GridTooLarge { .. })));
    assert!(!short.is_well_formed());
    assert!(!short.is_blocked_cell(7, 7));
}

#[test]
fn digest_carries_the_static_source_obstacle_grid_for_local_find_path() {
    // Arrange
    use crate::navigation::source_path::{ObstacleClass, SourceObstacleGrid};
    let grid = SourceObstacleGrid::from_classes(
        2,
        2,
        vec![
            ObstacleClass::Passable,
            ObstacleClass::LowObstacle,
            ObstacleClass::MapObstacle,
            ObstacleClass::Passable,
        ],
    )
    .unwrap();
    let mut full = resource(&[(1, 0)]);
    full.obstacles = Some(grid.clone());

    // Act
    let digest = MapNavDigest::from_resource(&full).unwrap();

    // Assert
    assert_eq!(digest.obstacles, Some(grid));
}
