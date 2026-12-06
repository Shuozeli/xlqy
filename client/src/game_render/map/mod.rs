use std::sync::atomic::{AtomicBool, Ordering};

use bevy::prelude::*;

use crate::movement_sync::WorldView;
use crate::{game_render::world_sync::SceneObjectIndex, game_render::WorldVisualRegistry, MapGrid};
mod tile_observation;
pub(super) use tile_observation::observe as tile_scene_observation;

mod prefetch;
pub(super) use prefetch::warm_portal_destinations;

mod animation;
pub(super) use animation::advance_object_animation;
pub use animation::MapObjectAnimation;

/// Whether the current map's visible ground tiles and on-screen scene objects
/// have finished loading so lower-priority background warmers may proceed.
static VIEWPORT_MAP_READY: AtomicBool = AtomicBool::new(false);

pub(crate) fn is_viewport_map_ready() -> bool {
    VIEWPORT_MAP_READY.load(Ordering::Relaxed)
}

pub(crate) fn reset_viewport_map_ready() {
    VIEWPORT_MAP_READY.store(false, Ordering::Relaxed);
}

/// Frame-0 sprite of a static object, or this tick's frame of an animated
/// one (`KmObj::DrawImage` draws `m_Frame + m_Dir * m_DirFrm`, `m_Dir` = 0).
fn object_image(
    assets: &AssetServer,
    registry: &mut WorldVisualRegistry,
    animation: &mut MapObjectAnimation,
    (ground, index): (bool, usize),
    object: &xlqy_core::MapSceneObject,
    reference: &str,
    key: &str,
) -> Handle<Image> {
    let frame = animation.frame(ground, index);
    match animation::frame_sprite(reference, frame).filter(|_| object.frame_count > 1) {
        Some(sprite) => animation.image(assets, key, crate::static_asset_url(&sprite)),
        None => registry.image(assets, crate::static_asset_url(reference)),
    }
}

const MARGIN: f32 = 192.0;

/// The drawn neighbourhood of the (画面缩放) view (see `intersects_view`).
fn view_rect(camera: Vec2, view: WorldView) -> (f32, f32, f32, f32) {
    let (left, top, right, bottom) = view.rect(camera);
    (left - MARGIN, top - MARGIN, right + MARGIN, bottom + MARGIN)
}

/// Candidate objects near `rect` from the persistent index, ascending.
fn index_near(index: &SceneObjectIndex, rect: (f32, f32, f32, f32), ground: bool) -> Vec<usize> {
    if ground {
        index.ground_near(rect)
    } else {
        index.scene_near(rect)
    }
}

fn intersects_view(x1: f32, y1: f32, x2: f32, y2: f32, near: (f32, f32, f32, f32)) -> bool {
    x2 >= near.0 && x1 <= near.2 && y2 >= near.1 && y1 <= near.3
}

const LOADING_GRID_CELL: f32 = 256.0;

fn tile_placeholder_color(row: i32, col: i32) -> Color {
    if (row + col).rem_euclid(2) == 0 {
        Color::srgb(0.11, 0.13, 0.10)
    } else {
        Color::srgb(0.09, 0.11, 0.08)
    }
}

fn fallback_grid_range(camera: Vec2, view: WorldView) -> (i32, i32, i32, i32) {
    let (left, top, right, bottom) = view.rect(camera);
    let c0 = (left / LOADING_GRID_CELL).floor() as i32;
    let c1 = (right / LOADING_GRID_CELL).ceil() as i32;
    let r0 = (top / LOADING_GRID_CELL).floor() as i32;
    let r1 = (bottom / LOADING_GRID_CELL).ceil() as i32;
    (c0, c1, r0, r1)
}

#[allow(clippy::too_many_arguments)]
pub fn spawn(
    commands: &mut Commands,
    assets: &AssetServer,
    grid: &MapGrid,
    (camera, scale, view): (Vec2, f32, WorldView),
    scene_depths: &[f32],
    objects: &SceneObjectIndex,
    registry: &mut WorldVisualRegistry,
    animation: &mut MapObjectAnimation,
) {
    registry.upsert(
        commands,
        "map.background",
        (
            Sprite::from_color(
                Color::srgb(0.08, 0.10, 0.08),
                view.half_extents() * 2.0 * scale,
            ),
            Transform::from_xyz(0.0, 0.0, -900.0),
        ),
    );
    let mut viewport_settled = false;
    if grid.tile_cols > 0 && grid.tile_rows > 0 && !grid.tile_base.is_empty() {
        viewport_settled = true;
        let cell_w = grid.world_w / grid.tile_cols as f32;
        let cell_h = grid.world_h / grid.tile_rows as f32;
        let (left, top, right, bottom) = view.rect(camera);
        let c0 = (left / cell_w).floor().max(0.0) as u32;
        let c1 = (right / cell_w)
            .ceil()
            .min(grid.tile_cols.saturating_sub(1) as f32) as u32;
        let r0 = (top / cell_h).floor().max(0.0) as u32;
        let r1 = (bottom / cell_h)
            .ceil()
            .min(grid.tile_rows.saturating_sub(1) as f32) as u32;
        for row in r0..=r1 {
            for col in c0..=c1 {
                let Some(name) = grid.tile_name(row, col) else {
                    continue;
                };
                let url = format!("{}/{}.png", grid.tile_base, name);
                let image = registry.image(assets, url);
                let x = (col as f32 * cell_w + cell_w * 0.5 - camera.x) * scale;
                let y = -(row as f32 * cell_h + cell_h * 0.5 - camera.y) * scale;
                let state = assets.load_state(image.id());
                if !matches!(
                    state,
                    bevy::asset::LoadState::Loaded | bevy::asset::LoadState::Failed(_)
                ) {
                    viewport_settled = false;
                }
                if !matches!(state, bevy::asset::LoadState::Loaded) {
                    registry.upsert(
                        commands,
                        format!("map.tile-placeholder.{row}.{col}"),
                        (
                            Sprite::from_color(
                                tile_placeholder_color(row as i32, col as i32),
                                Vec2::new((cell_w - 1.0).max(1.0), (cell_h - 1.0).max(1.0)) * scale,
                            ),
                            Transform::from_xyz(x, y, -805.0),
                        ),
                    );
                }
                registry.upsert(
                    commands,
                    format!("map.tile.{row}.{col}"),
                    (
                        Sprite {
                            image,
                            // 0.5 screen-pixel seam overlap prevents hairline cracks between
                            // adjacent 128x64 tiles while scrolling at fractional zoom/DPR.
                            custom_size: Some(Vec2::new(cell_w, cell_h) * scale + Vec2::splat(0.5)),
                            ..default()
                        },
                        Transform::from_xyz(x, y, -800.0),
                    ),
                );
            }
        }
    } else if !grid.img.is_empty() && grid.world_w > 0.0 {
        let image = registry.image(assets, grid.img.clone());
        let state = assets.load_state(image.id());
        viewport_settled = matches!(
            state,
            bevy::asset::LoadState::Loaded | bevy::asset::LoadState::Failed(_)
        );
        if !matches!(state, bevy::asset::LoadState::Loaded) {
            let (c0, c1, r0, r1) = fallback_grid_range(camera, view);
            for row in r0..=r1 {
                for col in c0..=c1 {
                    let x = (col as f32 * LOADING_GRID_CELL + LOADING_GRID_CELL * 0.5 - camera.x)
                        * scale;
                    let y = -(row as f32 * LOADING_GRID_CELL + LOADING_GRID_CELL * 0.5 - camera.y)
                        * scale;
                    registry.upsert(
                        commands,
                        format!("map.loading-grid.{row}.{col}"),
                        (
                            Sprite::from_color(
                                tile_placeholder_color(row, col),
                                Vec2::splat((LOADING_GRID_CELL - 2.0) * scale),
                            ),
                            Transform::from_xyz(x, y, -805.0),
                        ),
                    );
                }
            }
        }
        registry.upsert(
            commands,
            "map.full",
            (
                Sprite {
                    image,
                    custom_size: Some(Vec2::new(grid.world_w, grid.world_h) * scale),
                    ..default()
                },
                Transform::from_xyz(
                    (grid.world_w * 0.5 - camera.x) * scale,
                    -(grid.world_h * 0.5 - camera.y) * scale,
                    -800.0,
                ),
            ),
        );
    } else {
        // Map FBS is still streaming in: show a lightweight camera-aligned
        // ground checkerboard so movement gives immediate visual feedback.
        let (c0, c1, r0, r1) = fallback_grid_range(camera, view);
        for row in r0..=r1 {
            for col in c0..=c1 {
                let x =
                    (col as f32 * LOADING_GRID_CELL + LOADING_GRID_CELL * 0.5 - camera.x) * scale;
                let y =
                    -(row as f32 * LOADING_GRID_CELL + LOADING_GRID_CELL * 0.5 - camera.y) * scale;
                registry.upsert(
                    commands,
                    format!("map.loading-grid.{row}.{col}"),
                    (
                        Sprite::from_color(
                            tile_placeholder_color(row, col),
                            Vec2::splat((LOADING_GRID_CELL - 2.0) * scale),
                        ),
                        Transform::from_xyz(x, y, -805.0),
                    ),
                );
            }
        }
    }
    let near = view_rect(camera, view);
    for index in index_near(objects, near, true) {
        let object = &grid.obj_ground[index];
        let Some((x1, y1, x2, y2)) = crate::scene_object_rect(object) else {
            continue;
        };
        if !intersects_view(x1, y1, x2, y2, near) {
            continue;
        };
        let Some(reference) = crate::scene_object_sprite(object) else {
            continue;
        };
        let key = format!("map.ground.{index}");
        let at = (true, index);
        let image = object_image(assets, registry, animation, at, object, reference, &key);
        if !matches!(
            assets.load_state(image.id()),
            bevy::asset::LoadState::Loaded | bevy::asset::LoadState::Failed(_)
        ) {
            viewport_settled = false;
        }
        let size = Vec2::new(x2 - x1, y2 - y1) * scale;
        let x = ((x1 + x2) * 0.5 - camera.x) * scale;
        let y = -((y1 + y2) * 0.5 - camera.y) * scale;
        registry.upsert(
            commands,
            key,
            (
                Sprite {
                    image,
                    custom_size: Some(size),
                    ..default()
                },
                // Source KmMapDraw::InsertTile orders ground objects by
                // m_Level, which KmObjList::InitDrawList sets to the object's
                // index in the map list: later objects paint over earlier
                // ones. Stay between the map plane (-800) and scene (>= 0).
                Transform::from_xyz(x, y, -700.0 + index as f32 * 0.01),
            ),
        );
    }
    for index in index_near(objects, near, false) {
        let object = &grid.obj_scene[index];
        let Some((x1, y1, x2, y2)) = crate::scene_object_rect(object) else {
            continue;
        };
        if !intersects_view(x1, y1, x2, y2, near) {
            continue;
        };
        let Some(reference) = crate::scene_object_sprite(object) else {
            continue;
        };
        let key = format!("map.scene.{index}");
        let at = (false, index);
        let image = object_image(assets, registry, animation, at, object, reference, &key);
        if !matches!(
            assets.load_state(image.id()),
            bevy::asset::LoadState::Loaded | bevy::asset::LoadState::Failed(_)
        ) {
            viewport_settled = false;
        }
        let size = Vec2::new(x2 - x1, y2 - y1) * scale;
        let x = ((x1 + x2) * 0.5 - camera.x) * scale;
        let y = -((y1 + y2) * 0.5 - camera.y) * scale;
        registry.upsert(
            commands,
            key,
            (
                Sprite {
                    image,
                    custom_size: Some(size),
                    ..default()
                },
                Transform::from_xyz(x, y, scene_depths.get(index).copied().unwrap_or_default()),
            ),
        );
    }
    VIEWPORT_MAP_READY.store(viewport_settled, Ordering::Relaxed);
    // Start speculative off-screen halo prefetch ONLY once all visible viewport
    // ground tiles and scene objects have settled, so 512 off-screen halo
    // images never starve visible ground tiles in FIFO fetch/decode queues.
    if viewport_settled {
        let halo_key = (
            grid.loaded_for.clone(),
            (camera.x / 96.0).floor() as i32,
            (camera.y / 96.0).floor() as i32,
            (view.zoom() * 100.0).round() as u8,
            grid.obj_ground.len() + grid.obj_scene.len(),
        );
        registry.refresh_map_halo(assets, halo_key, || {
            prefetch::frame_urls_in(grid, (camera, view), objects)
        });
    }
}

#[cfg(test)]
mod ground_order_tests;
#[cfg(test)]
mod zoom_tests;

#[cfg(test)]
mod tests {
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
}
