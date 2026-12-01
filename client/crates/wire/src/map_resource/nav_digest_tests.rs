use super::*;
use xlqy_core::{MapCoord, MapResource};

fn digest() -> MapNavDigest {
    MapNavDigest::from_resource(&MapResource {
        map: "苏州".into(),
        cell_width: 64.0,
        cell_height: 32.0,
        blocked: vec![MapCoord { x: 3, y: 1 }, MapCoord { x: 0, y: 4 }],
        npc_placements: vec![MapNpcPlacement {
            name: "酒楼伙计".into(),
            x: 1200,
            y: 640,
            behavior: MapNpcBehavior::Friendly,
        }],
        ..Default::default()
    })
    .unwrap()
}

#[test]
fn nav_digest_round_trips_through_the_static_file() {
    // Arrange
    let original = digest();

    // Act
    let decoded = decode_map_nav_digest(&encode_map_nav_digest(&original));

    // Assert
    assert_eq!(decoded, Some(original));
}

#[test]
fn truncated_or_foreign_bytes_fail_closed() {
    // Arrange
    let bytes = encode_map_nav_digest(&digest());

    // Act
    let truncated = decode_map_nav_digest(&bytes[..bytes.len() - 3]);
    let garbage = decode_map_nav_digest(&[1, 2, 3]);

    // Assert
    assert_eq!((truncated, garbage), (None, None));
}

#[test]
fn an_unnamed_map_or_a_short_bit_vector_fails_closed() {
    // Arrange
    let mut unnamed = digest();
    unnamed.map.clear();
    let mut short = digest();
    short.blocked_bits.pop();
    let mut blank_npc = digest();
    blank_npc.npc_placements[0].name = "  ".into();

    // Act
    let decoded = [unnamed, short, blank_npc]
        .map(|digest| decode_map_nav_digest(&encode_map_nav_digest(&digest)));

    // Assert
    assert_eq!(decoded, [None, None, None]);
}

#[test]
fn every_behavior_survives_and_other_versions_fail_closed() {
    // Arrange
    let mut all = digest();
    for behavior in [MapNpcBehavior::PassiveEnemy, MapNpcBehavior::ActiveEnemy] {
        all.npc_placements.push(MapNpcPlacement {
            name: format!("{behavior:?}"),
            behavior,
            ..Default::default()
        });
    }
    let mut b = FlatBufferBuilder::new();
    let map = b.create_string("苏州");
    let root = p::WebMapNavDigest::create(
        &mut b,
        &p::WebMapNavDigestArgs {
            version: 2,
            map: Some(map),
            ..Default::default()
        },
    );
    b.finish_size_prefixed(root, None);

    // Act
    let round_trip = decode_map_nav_digest(&encode_map_nav_digest(&all));
    let future = decode_map_nav_digest(b.finished_data());

    // Assert
    assert_eq!(round_trip, Some(all));
    assert_eq!(future, None);
}

fn obstacle_grid() -> xlqy_core::navigation::source_path::SourceObstacleGrid {
    use xlqy_core::navigation::source_path::{ObstacleClass, SourceObstacleGrid};
    SourceObstacleGrid::from_classes(
        3,
        2,
        vec![
            ObstacleClass::Passable,
            ObstacleClass::LowObstacle,
            ObstacleClass::MapObstacle,
            ObstacleClass::Passable,
            ObstacleClass::Passable,
            ObstacleClass::MapObstacle,
        ],
    )
    .unwrap()
}

#[test]
fn the_static_obstacle_grid_round_trips_through_the_static_file() {
    // Arrange
    let mut original = digest();
    original.obstacles = Some(obstacle_grid());

    // Act
    let decoded = decode_map_nav_digest(&encode_map_nav_digest(&original));

    // Assert
    assert_eq!(
        decoded.and_then(|digest| digest.obstacles),
        Some(obstacle_grid())
    );
}

#[test]
fn a_digest_without_the_grid_still_decodes_without_one() {
    // Arrange: files compiled before the grid was appended.
    let original = digest();

    // Act
    let decoded = decode_map_nav_digest(&encode_map_nav_digest(&original)).unwrap();

    // Assert
    assert_eq!(decoded.obstacles, None);
    assert_eq!(decoded.npc_placements, original.npc_placements);
}
