use super::decode::map_resource;
use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::navigation::source_path::{ObstacleClass, SourceObstacleGrid};

fn frame(columns: u32, rows: u32, classes: Option<&[u8]>) -> Vec<u8> {
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let map = builder.create_string("杭州城");
    let classes = classes.map(|bytes| builder.create_vector(bytes));
    let resource = p::S2cMapResource::create(
        &mut builder,
        &p::S2cMapResourceArgs {
            map: Some(map),
            obstacle_columns: columns,
            obstacle_rows: rows,
            obstacle_classes: classes,
            ..Default::default()
        },
    );
    builder.finish(resource, None);
    builder.finished_data().to_vec()
}

#[test]
fn packed_obstacle_grid_decodes_into_the_map_resource() {
    // Arrange
    let grid = SourceObstacleGrid::from_classes(
        3,
        1,
        vec![
            ObstacleClass::Passable,
            ObstacleClass::LowObstacle,
            ObstacleClass::MapObstacle,
        ],
    )
    .unwrap();
    let bytes = frame(3, 1, Some(&grid.pack()));

    // Act
    let resource = map_resource(flatbuffers::root::<p::S2cMapResource>(&bytes).unwrap());

    // Assert
    assert_eq!(resource.obstacles, Some(grid));
}

#[test]
fn malformed_obstacle_grid_fails_closed_to_no_grid() {
    // Arrange: three cells need one byte; class 3 is not a source value.
    let bytes = frame(3, 1, Some(&[0b11_00_00]));

    // Act
    let resource = map_resource(flatbuffers::root::<p::S2cMapResource>(&bytes).unwrap());

    // Assert
    assert_eq!(resource.obstacles, None);
}

#[test]
fn frame_without_a_grid_has_no_obstacles() {
    // Arrange
    let bytes = frame(0, 0, None);

    // Act
    let resource = map_resource(flatbuffers::root::<p::S2cMapResource>(&bytes).unwrap());

    // Assert
    assert_eq!(resource.obstacles, None);
    assert_eq!(resource.map, "杭州城");
}
