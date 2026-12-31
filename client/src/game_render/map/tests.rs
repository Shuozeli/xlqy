use super::*;

#[test]
fn scene_culling_keeps_intersections_and_rejects_distant_objects() {
    let near = view_rect(Vec2::new(1_000.0, 1_000.0), WorldView::default());
    assert!(intersects_view(900.0, 900.0, 1_100.0, 1_100.0, near));
    assert!(intersects_view(1_590.0, 900.0, 1_610.0, 920.0, near));
    assert!(!intersects_view(2_000.0, 2_000.0, 2_100.0, 2_100.0, near));
}

#[test]
fn loading_ground_placeholder_alternates_tones_and_covers_viewport() {
    assert_ne!(tile_placeholder_color(0, 0), tile_placeholder_color(0, 1));
    assert_eq!(tile_placeholder_color(0, 0), tile_placeholder_color(1, 1));
    let (c0, c1, r0, r1) = fallback_grid_range(Vec2::new(512.0, 512.0), WorldView::default());
    assert!(c0 <= 0 && c1 >= 4);
    assert!(r0 <= 0 && r1 >= 3);
}

#[test]
fn map_spawn_emits_loading_grid_and_tile_placeholders_until_tile_is_loaded() {
    // 1. Unloaded map (.fbs not arrived yet) spawns fallback loading grid.
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_asset::<Image>()
        .insert_resource(MapGrid::default())
        .init_resource::<WorldVisualRegistry>()
        .init_resource::<MapObjectAnimation>()
        .add_systems(
            Update,
            |mut commands: Commands,
             assets: Res<AssetServer>,
             grid: Res<MapGrid>,
             mut registry: ResMut<WorldVisualRegistry>,
             mut animation: ResMut<MapObjectAnimation>| {
                registry.begin();
                spawn(
                    &mut commands,
                    &assets,
                    &grid,
                    (Vec2::new(400.0, 300.0), 1.0, WorldView::default()),
                    &[],
                    &crate::game_render::world_sync::SceneObjectIndex::of(&grid),
                    &mut registry,
                    &mut animation,
                );
                registry.finish(&mut commands);
            },
        );
    app.update();
    assert!(
        app.world()
            .resource::<WorldVisualRegistry>()
            .entities
            .keys()
            .any(|key| key.starts_with("map.loading-grid.")),
        "unloaded map should spawn ground loading grid placeholders"
    );

    // 2. Loaded grid with an unloaded tile image spawns map.tile-placeholder.0.0.
    let mut tiled = MapGrid::default();
    tiled.world_w = 512.0;
    tiled.world_h = 512.0;
    tiled.tile_cols = 1;
    tiled.tile_rows = 1;
    tiled.tile_base = "xlqy://static/maps/test".into();
    tiled.tile_names = vec!["0_0".into()];
    tiled.tile_indices = vec![1];
    app.insert_resource(tiled);
    app.update();
    assert!(
        app.world()
            .resource::<WorldVisualRegistry>()
            .entities
            .contains_key("map.tile-placeholder.0.0"),
        "unloaded tile should display a ground tile placeholder"
    );

    // 3. Once the tile handle is Loaded, the placeholder is removed.
    let loaded_handle = app
        .world_mut()
        .resource::<AssetServer>()
        .add(Image::default());
    let mut registry = app.world_mut().resource_mut::<WorldVisualRegistry>();
    registry.prepared_images.replace_with(
        ["xlqy://static/maps/test/0_0.png".to_owned()],
        1,
        |_| false,
        |_| loaded_handle.clone(),
    );
    app.update();
    assert!(
        !app.world()
            .resource::<WorldVisualRegistry>()
            .entities
            .contains_key("map.tile-placeholder.0.0"),
        "loaded tile must despawn its placeholder"
    );
}
