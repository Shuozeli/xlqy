use super::frame_urls;
use crate::MapGrid;
use bevy::prelude::Vec2;

fn grid() -> MapGrid {
    MapGrid {
        world_w: 6400.0,
        world_h: 400.0,
        tile_cols: 16,
        tile_rows: 1,
        tile_names: (0..16).map(|i| format!("tile{i}")).collect(),
        tile_indices: (1..=16).collect(),
        tile_base: "maps/demo".into(),
        ..Default::default()
    }
}

#[test]
fn halo_loads_future_tiles_outside_draw_region_without_loading_entire_map() {
    // Arrange
    let grid = grid();
    // Act
    let urls = frame_urls(&grid, Vec2::new(1000.0, 200.0));
    // Assert
    assert!(urls.contains(&"maps/demo/tile5.png".into()));
    assert!(!urls.contains(&"maps/demo/tile15.png".into()));
    assert!(urls.len() <= 512);
}

#[test]
fn repeated_tile_names_keep_one_request() {
    // Arrange
    let mut grid = grid();
    grid.tile_indices.fill(1);
    // Act
    let urls = frame_urls(&grid, Vec2::new(1000.0, 200.0));
    // Assert
    assert_eq!(urls, ["maps/demo/tile0.png"]);
}

#[test]
fn nonfinite_camera_does_not_issue_requests() {
    // Arrange
    let grid = grid();
    // Act
    let urls = frame_urls(&grid, Vec2::new(f32::NAN, 0.0));
    // Assert
    assert!(urls.is_empty());
}

#[test]
fn malformed_dense_tile_grid_cannot_create_unbounded_work() {
    // Arrange
    let grid = MapGrid {
        world_w: 1.0,
        world_h: 1.0,
        tile_cols: u32::MAX,
        tile_rows: u32::MAX,
        tile_base: "maps/demo".into(),
        ..Default::default()
    };
    // Act
    let urls = frame_urls(&grid, Vec2::ZERO);
    // Assert
    assert!(urls.is_empty());
}

fn portal(x: i64, y: i64, to: &str) -> xlqy_core::Portal {
    xlqy_core::Portal {
        x,
        y,
        to: to.into(),
    }
}

#[test]
fn only_nearby_portals_to_other_maps_are_warmed_once_per_visit() {
    // Arrange
    let mut visit = super::portal::Visit::default();
    let portals = [
        portal(400, 300, "天目山"),
        portal(400, 320, "天目山"),
        portal(27_000, 19_000, "天台山"),
        portal(500, 300, "杭州城"),
    ];
    let at = Vec2::new(900.0, 600.0);
    visit.due("杭州城", at, &portals);

    // Act
    let again = visit.due("杭州城", at, &portals);

    // Assert
    assert!(again.is_empty());
}

#[test]
fn the_first_approach_warms_each_nearby_destination_once() {
    // Arrange
    let mut visit = super::portal::Visit::default();
    let portals = [
        portal(400, 300, "天目山"),
        portal(400, 320, "天目山"),
        portal(27_000, 19_000, "天台山"),
        portal(500, 300, "杭州城"),
    ];

    // Act
    let due = visit.due("杭州城", Vec2::new(900.0, 600.0), &portals);

    // Assert
    assert_eq!(due, ["天目山"]);
}

#[test]
fn a_new_map_visit_resets_and_the_per_visit_bound_holds() {
    // Arrange
    let mut visit = super::portal::Visit::default();
    let portals: Vec<_> = (0..6)
        .map(|index| portal(100 * index, 0, &format!("map{index}")))
        .collect();
    visit.due("甲", Vec2::ZERO, &portals);

    // Act
    let next = visit.due("乙", Vec2::ZERO, &portals);

    // Assert
    assert_eq!(next.len(), super::portal::MAX_PER_VISIT);
    assert_eq!(next[0], "map0");
}

/// Every typed map of the checkout `assets/maps` package.
fn package_maps() -> Vec<MapGrid> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/maps");
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .expect("checkout assets/maps")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "fbs"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let bytes = std::fs::read(&path).unwrap();
            let xlqy_wire::S2cKind::MapResource(resource) = xlqy_wire::decode_s2c(&bytes) else {
                panic!("{} is not a typed map frame", path.display());
            };
            let mut grid = MapGrid::default();
            grid.apply_resource(*resource, str::to_owned);
            grid
        })
        .collect()
}

#[test]
fn every_map_keeps_the_view_warm_within_the_pool_from_100_to_50_percent() {
    // Arrange: every typed map, cameras every 512 px, at 100%, 70% and 50%.
    // Measured peaks (halo candidates): 巫山 252 at 100%, 349 at 70% and
    // 555 at 50%, only the last above the 512-image pool.
    use xlqy_core::system_settings::WorldZoom;
    let maps = package_maps();
    let steps = [WorldZoom::Full, WorldZoom::Seventy, WorldZoom::Fifty];

    // Act
    let mut uncovered = Vec::new();
    let mut peaks = [(0usize, String::new()), (0, String::new()), (0, String::new())];
    for grid in &maps {
        let index = crate::game_render::world_sync::SceneObjectIndex::of(grid);
        for (step, peak) in steps.iter().zip(peaks.iter_mut()) {
            let view = crate::movement_sync::WorldView::for_map(step.factor(), grid.world_w, grid.world_h);
            // Everything within the view plus the 192 px draw margin.
            let reach = view.half_extents().max_element() + 192.0;
            let mut y = 0.0;
            while y <= grid.world_h {
                let mut x = 0.0;
                while x <= grid.world_w {
                    let camera = view.camera_center(Vec2::new(x, y), grid.world_w, grid.world_h);
                    let all = super::plan::candidates(grid, (camera, view), Vec2::ZERO, &index);
                    let kept = super::frame_urls_in(grid, (camera, view), Vec2::ZERO, &index);
                    if all.len() > peak.0 {
                        *peak = (all.len(), grid.loaded_for.clone());
                    }
                    let missing =
                        all.iter().filter(|(url, wanted)| wanted.distance <= reach && !kept.contains(url)).count();
                    if kept.len() > super::plan::MAX_IMAGES || missing > 0 {
                        uncovered.push((step.percent(), grid.loaded_for.clone(), camera, missing));
                    }
                    x += 512.0;
                }
                y += 512.0;
            }
        }
    }
    println!("{} maps; halo peak images at 100/70/50%: {peaks:?}", maps.len());

    // Assert: never over the pool, and the drawn view is always warm.
    assert!(maps.len() > 50, "only {} typed maps", maps.len());
    assert!(uncovered.is_empty(), "{:?}", &uncovered[..uncovered.len().min(8)]);
}

#[test]
fn an_overfull_halo_keeps_the_images_nearest_the_camera() {
    // Arrange: 80 x 20 distinct 80 px tiles; the halo at 50% exceeds 512.
    let grid = MapGrid {
        world_w: 6_400.0,
        world_h: 1_600.0,
        tile_cols: 80,
        tile_rows: 20,
        tile_names: (0..1_600).map(|i| format!("t{i}")).collect(),
        tile_indices: (1..=1_600).collect(),
        tile_base: "maps/dense".into(),
        ..Default::default()
    };
    let view = crate::movement_sync::WorldView::for_map(0.5, grid.world_w, grid.world_h);
    let camera = Vec2::new(3_200.0, 800.0);
    let index = crate::game_render::world_sync::SceneObjectIndex::of(&grid);

    // Act
    let kept = super::frame_urls_in(&grid, (camera, view), Vec2::ZERO, &index);

    // Assert: the pool is full, the tile under the camera is kept and the
    // farthest halo corner is dropped.
    assert_eq!(kept.len(), super::plan::MAX_IMAGES);
    assert!(kept.contains(&format!("maps/dense/t{}.png", 10 * 80 + 40)));
    assert!(!kept.contains(&format!("maps/dense/t{}.png", 19 * 80 + 53)));
}
