use std::collections::BTreeMap;

use bevy::prelude::Vec2;

use crate::game_render::world_sync::SceneObjectIndex;
use crate::movement_sync::WorldView;
use crate::MapGrid;

const MARGIN: f32 = 768.0;
/// The map image pool size (`prepared_map_images`).
pub(super) const MAX_IMAGES: usize = 512;

/// A bounded halo outside the draw/culling region. Keep its handles alive while
/// approaching, so newly visible map sprites are not first fetched on that frame.
#[cfg(test)]
pub(crate) fn frame_urls(grid: &MapGrid, camera: Vec2) -> Vec<String> {
    frame_urls_in(grid, (camera, WorldView::default()), &SceneObjectIndex::of(grid))
}

/// Images to keep warm around the (画面缩放) view; objects come from `index`.
/// A dense map seen at 50% can need more than the pool holds (情缘岛: the
/// halo alone exceeds 512 images); then the images nearest the camera win,
/// so the view itself is always covered first.
pub(crate) fn frame_urls_in(
    grid: &MapGrid,
    (camera, view): (Vec2, WorldView),
    index: &SceneObjectIndex,
) -> Vec<String> {
    let mut nearest: Vec<_> = candidates(grid, (camera, view), index).into_iter().collect();
    nearest.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    nearest.truncate(MAX_IMAGES);
    nearest.into_iter().map(|(url, _)| url).collect()
}

/// Every image of the halo with its distance from `camera` (unbounded by
/// the pool, but bounded by the tile-grid guard and the scene index).
pub(super) fn candidates(
    grid: &MapGrid,
    (camera, view): (Vec2, WorldView),
    index: &SceneObjectIndex,
) -> BTreeMap<String, f32> {
    let mut urls = BTreeMap::new();
    if !camera.is_finite() || !grid.world_w.is_finite() || !grid.world_h.is_finite() {
        return urls;
    }
    let half = view.half_extents();
    let left = camera.x - half.x - MARGIN;
    let right = camera.x + half.x + MARGIN;
    let top = camera.y - half.y - MARGIN;
    let bottom = camera.y + half.y + MARGIN;
    let mut insert = |url: String, center: Vec2| {
        let distance = center.distance(camera);
        let entry = urls.entry(url).or_insert(distance);
        *entry = entry.min(distance);
    };
    if grid.tile_cols > 0 && grid.tile_rows > 0 && !grid.tile_base.is_empty() {
        if grid.world_w <= 0.0 || grid.world_h <= 0.0 {
            return BTreeMap::new();
        }
        let cw = grid.world_w / grid.tile_cols as f32;
        let ch = grid.world_h / grid.tile_rows as f32;
        let c0 = (left / cw)
            .floor()
            .max(0.0)
            .min((grid.tile_cols - 1) as f32) as u32;
        let c1 = (right / cw)
            .ceil()
            .max(0.0)
            .min((grid.tile_cols - 1) as f32) as u32;
        let r0 = (top / ch).floor().max(0.0).min((grid.tile_rows - 1) as f32) as u32;
        let r1 = (bottom / ch)
            .ceil()
            .max(0.0)
            .min((grid.tile_rows - 1) as f32) as u32;
        if c1 < c0
            || r1 < r0
            || (u64::from(c1 - c0) + 1).saturating_mul(u64::from(r1 - r0) + 1) > 4096
        {
            return BTreeMap::new();
        }
        for row in r0..=r1 {
            for col in c0..=c1 {
                if let Some(name) = grid.tile_name(row, col) {
                    let (x, y) = (col as f32 * cw, row as f32 * ch);
                    let nearest = Vec2::new(camera.x.max(x).min(x + cw), camera.y.max(y).min(y + ch));
                    insert(format!("{}/{}.png", grid.tile_base, name), nearest);
                }
            }
        }
    } else if !grid.img.is_empty() && grid.world_w > 0.0 {
        insert(grid.img.clone(), camera);
    }
    let near = (left, top, right, bottom);
    let ground = index.ground_near(near).into_iter().map(|i| &grid.obj_ground[i]);
    let scene = index.scene_near(near).into_iter().map(|i| &grid.obj_scene[i]);
    for object in ground.chain(scene) {
        let Some((x1, y1, x2, y2)) = crate::scene_object_rect(object) else {
            continue;
        };
        if x2 < left || x1 > right || y2 < top || y1 > bottom {
            continue;
        }
        if let Some(reference) = crate::scene_object_sprite(object) {
            let nearest = Vec2::new(camera.x.max(x1).min(x2), camera.y.max(y1).min(y2));
            insert(crate::static_asset_url(reference), nearest);
        }
    }
    drop(insert);
    urls
}
