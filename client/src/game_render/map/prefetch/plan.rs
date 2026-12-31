use std::collections::BTreeMap;

use bevy::prelude::Vec2;

use crate::game_render::world_sync::SceneObjectIndex;
use crate::movement_sync::WorldView;
use crate::runtime_config::art_set;
use crate::MapGrid;

/// The map is loaded as the player walks: this far around the view, a little
/// more than what is drawn (`map::MARGIN`), and further where the view is
/// moving to. What is left behind is released (`image_cache`).
const AROUND: f32 = 256.0;
const AHEAD: f32 = 512.0;
/// The map image pool size (`prepared_map_images`).
pub(super) const MAX_IMAGES: usize = 512;
/// The memory those images may take (`art_set::map_picture_bytes`).
pub(super) const MAX_BYTES: u64 = 256 * 1024 * 1024;

/// An image of the halo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Wanted {
    /// From the camera to the nearest place that shows it.
    pub distance: f32,
    /// Pixels of the original picture.
    pub pixels: u64,
}

/// A bounded halo outside the draw/culling region. Keep its handles alive while
/// approaching, so newly visible map sprites are not first fetched on that frame.
#[cfg(test)]
pub(crate) fn frame_urls(grid: &MapGrid, camera: Vec2) -> Vec<String> {
    frame_urls_in(grid, (camera, WorldView::default()), Vec2::ZERO, &SceneObjectIndex::of(grid))
}

/// Images to keep warm around the (画面缩放) view; objects come from `index`.
/// A dense map seen at 50% can need more than the pool holds (情缘岛: the
/// halo alone exceeds 512 images); then the images nearest the camera win,
/// so the view itself is always covered first. `heading`: see [`Heading`].
pub(crate) fn frame_urls_in(
    grid: &MapGrid,
    (camera, view): (Vec2, WorldView),
    heading: Vec2,
    index: &SceneObjectIndex,
) -> Vec<String> {
    let mut nearest: Vec<_> = candidates(grid, (camera, view), heading, index).into_iter().collect();
    nearest.sort_by(|a, b| a.1.distance.total_cmp(&b.1.distance).then_with(|| a.0.cmp(&b.0)));
    nearest.truncate(within_budget(nearest.iter().map(|(_, wanted)| wanted.pixels), art_set::look(), art_set::blocks_read()));
    nearest.into_iter().map(|(url, _)| url).collect()
}

/// How many of the images, nearest first, the pool keeps.
fn within_budget(pixels: impl Iterator<Item = u64>, look: art_set::Look, packed: bool) -> usize {
    let bytes = pixels.scan(0, |total, pixels| {
        *total += art_set::map_picture_bytes(pixels, look, packed);
        Some(*total)
    });
    bytes.take(MAX_IMAGES).take_while(|total| *total <= MAX_BYTES).count()
}

/// Every image of the halo with its distance from `camera` (unbounded by
/// the pool, but bounded by the tile-grid guard and the scene index).
pub(super) fn candidates(
    grid: &MapGrid,
    (camera, view): (Vec2, WorldView),
    heading: Vec2,
    index: &SceneObjectIndex,
) -> BTreeMap<String, Wanted> {
    let mut urls = BTreeMap::new();
    if !camera.is_finite() || !grid.world_w.is_finite() || !grid.world_h.is_finite() {
        return urls;
    }
    let half = view.half_extents();
    let left = camera.x - half.x - AROUND - AHEAD * (-heading.x).max(0.0);
    let right = camera.x + half.x + AROUND + AHEAD * heading.x.max(0.0);
    let top = camera.y - half.y - AROUND - AHEAD * (-heading.y).max(0.0);
    let bottom = camera.y + half.y + AROUND + AHEAD * heading.y.max(0.0);
    let mut insert = |url: String, center: Vec2, size: Vec2| {
        let distance = center.distance(camera);
        let pixels = (size.x.max(1.0) * size.y.max(1.0)) as u64;
        let entry = urls.entry(url).or_insert(Wanted { distance, pixels });
        entry.distance = entry.distance.min(distance);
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
                    insert(format!("{}/{}.png", grid.tile_base, name), nearest, Vec2::new(cw, ch));
                }
            }
        }
    } else if !grid.img.is_empty() && grid.world_w > 0.0 {
        insert(grid.img.clone(), camera, Vec2::new(grid.world_w, grid.world_h));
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
            insert(crate::static_asset_url(reference), nearest, Vec2::new(x2 - x1, y2 - y1));
        }
    }
    drop(insert);
    urls
}

#[cfg(test)]
mod tests {
    use super::*;
    use xlqy_core::system_settings::ArtSet;

    #[test]
    fn the_pool_keeps_fewer_images_when_each_takes_more_memory() {
        // Arrange: 600 pictures of 400x300.
        let looks = [
            (ArtSet::Original, false, true),
            (ArtSet::Enlarged, true, true),
            (ArtSet::Enlarged, true, false),
            (ArtSet::Enlarged, false, true),
        ];

        // Act
        let kept = looks.map(|(set, blocks, packed)| {
            within_budget(std::iter::repeat_n(120_000, 600), art_set::Look { set, blocks }, packed)
        });

        // Assert
        assert_eq!(kept, [MAX_IMAGES, 139, 34, 34]);
    }
    #[test]
    fn the_map_is_loaded_further_where_the_player_goes_than_behind() {
        // Arrange: 64 x 64 distinct tiles of 128 pixels.
        let grid = MapGrid {
            world_w: 8_192.0,
            world_h: 8_192.0,
            tile_cols: 64,
            tile_rows: 64,
            tile_names: (0..4_096).map(|i| format!("t{i}")).collect(),
            tile_indices: (1..=4_096).collect(),
            tile_base: "maps/open".into(),
            ..Default::default()
        };
        let view = (Vec2::splat(4_160.0), WorldView::default());
        let index = SceneObjectIndex::of(&grid);
        let column = |url: &String| -> i32 {
            let name = url.rsplit_once("/t").unwrap().1.strip_suffix(".png").unwrap();
            name.parse::<i32>().unwrap() % 64
        };

        // Act
        let [standing, east] = [Vec2::ZERO, Vec2::X].map(|heading| {
            let found = candidates(&grid, view, heading, &index);
            let columns: Vec<_> = found.keys().map(column).collect();
            (*columns.iter().min().unwrap(), *columns.iter().max().unwrap())
        });

        // Assert
        assert_eq!(east.0, standing.0);
        assert_eq!(east.1, standing.1 + (AHEAD / 128.0) as i32);
    }
}
