use bevy::prelude::*;
use xlqy_core::MapSceneObject;

use super::{canvas_scene_objects, SceneObjectIndex};
use crate::MapGrid;

fn object(x1: i32, y1: i32, x2: i32, y2: i32) -> MapSceneObject {
    MapSceneObject {
        sprite: "png/source/object.png".into(),
        x: (x1 + x2) / 2,
        y: y2,
        x1,
        y1,
        x2,
        y2,
        ..Default::default()
    }
}

fn grid(objects: Vec<MapSceneObject>) -> MapGrid {
    MapGrid {
        loaded_for: "test-map".into(),
        world_w: 8_000.0,
        world_h: 8_000.0,
        obj_scene: objects,
        ..Default::default()
    }
}

/// The former per-frame filter over every object, for comparison.
fn brute_force(grid: &MapGrid, camera: Vec2) -> Vec<usize> {
    let view = (
        camera.x - 400.0,
        camera.y - 300.0,
        camera.x + 400.0,
        camera.y + 300.0,
    );
    grid.obj_scene
        .iter()
        .enumerate()
        .filter(|(_, object)| {
            let rect = super::object_bounds(object);
            rect.0 < view.2 && rect.2 > view.0 && rect.1 < view.3 && rect.3 > view.1
        })
        .map(|(index, _)| index)
        .collect()
}

#[test]
fn indexed_canvas_objects_match_the_full_scan_in_map_order() {
    // Arrange: a lattice of objects plus one spanning several buckets and one
    // without an image rectangle (actor-rectangle bounds).
    let mut objects = (0..400)
        .map(|i| {
            let (x, y) = ((i % 20) * 390, (i / 20) * 390);
            object(x, y, x + 120, y + 200)
        })
        .collect::<Vec<_>>();
    objects.push(object(0, 0, 3_000, 2_600));
    objects.push(MapSceneObject {
        x: 1_250,
        y: 1_250,
        ..Default::default()
    });
    let grid = grid(objects);
    let index = SceneObjectIndex::of(&grid);

    for camera in [
        Vec2::new(400.0, 300.0),
        Vec2::new(1_230.0, 1_177.0),
        Vec2::new(7_900.0, 7_900.0),
        Vec2::new(-200.0, 50.0),
    ] {
        // Act
        let indexed = canvas_scene_objects(&grid, &index, (camera, Default::default()));

        // Assert
        assert_eq!(indexed, brute_force(&grid, camera), "camera {camera}");
    }
}

#[test]
fn index_rebuilds_when_another_map_loads() {
    // Arrange
    let mut grid = grid(vec![object(0, 0, 100, 100)]);
    let mut index = SceneObjectIndex::of(&grid);
    grid.loaded_for = "next-map".into();
    grid.obj_scene = vec![object(5_000, 5_000, 5_100, 5_100)];

    // Act
    index.refresh(&grid);

    // Assert
    assert_eq!(
        canvas_scene_objects(&grid, &index, (Vec2::new(5_050.0, 5_050.0), Default::default())),
        vec![0]
    );
    assert!(canvas_scene_objects(&grid, &index, (Vec2::new(50.0, 50.0), Default::default())).is_empty());
}

#[test]
fn empty_map_has_no_canvas_objects() {
    // Arrange
    let grid = MapGrid::default();
    let index = SceneObjectIndex::of(&grid);

    // Act
    let indexed = canvas_scene_objects(&grid, &index, (Vec2::ZERO, Default::default()));

    // Assert
    assert!(indexed.is_empty());
}
