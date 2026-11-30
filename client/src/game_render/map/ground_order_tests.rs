//! Parity review M11: source `KmMapDraw::InsertTile` orders ground objects by
//! `m_Level` (their map-list index), so overlapping ground decals paint in a
//! stable order instead of sharing one depth.

use super::*;
use crate::game_render::WorldVisualKey;
use xlqy_core::MapSceneObject;

fn ground_object(sprite: &str) -> MapSceneObject {
    MapSceneObject {
        sprite: sprite.into(),
        x: 400,
        y: 300,
        x1: 300,
        y1: 200,
        x2: 500,
        y2: 400,
        frame_count: 1,
        ..Default::default()
    }
}

fn draw_map(
    mut commands: Commands,
    assets: Res<AssetServer>,
    grid: Res<MapGrid>,
    mut registry: ResMut<WorldVisualRegistry>,
    mut animation: ResMut<MapObjectAnimation>,
) {
    spawn(
        &mut commands,
        &assets,
        &grid,
        (Vec2::new(400.0, 300.0), 1.0, Default::default()),
        &[],
        &crate::game_render::world_sync::SceneObjectIndex::of(&grid),
        &mut registry,
        &mut animation,
    );
}

#[test]
fn overlapping_ground_objects_paint_in_map_list_order_between_map_and_scene() {
    // Arrange
    let mut grid = MapGrid::default();
    grid.obj_ground = vec![
        ground_object("/png/source/ground/first.png"),
        ground_object("/png/source/ground/second.png"),
        ground_object("/png/source/ground/third.png"),
    ];
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_asset::<Image>()
        .insert_resource(grid)
        .init_resource::<WorldVisualRegistry>()
        .init_resource::<MapObjectAnimation>()
        .add_systems(Update, draw_map);

    // Act
    app.update();

    // Assert
    let world = app.world_mut();
    let mut depths = world
        .query::<(&WorldVisualKey, &Transform)>()
        .iter(world)
        .filter_map(|(key, transform)| {
            key.0
                .strip_prefix("map.ground.")
                .map(|index| (index.parse::<usize>().unwrap(), transform.translation.z))
        })
        .collect::<Vec<_>>();
    depths.sort_by_key(|(index, _)| *index);
    assert_eq!(
        depths.iter().map(|(index, _)| *index).collect::<Vec<_>>(),
        vec![0, 1, 2]
    );
    assert!(depths.windows(2).all(|pair| pair[0].1 < pair[1].1));
    assert!(depths.iter().all(|(_, z)| *z > -800.0 && *z < 0.0));
}
