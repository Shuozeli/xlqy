//! The ground, painted in blocks of 4×8 source tiles.
//!
//! A phone shows about 180 tiles of 128×64 pixels, each a texture and a draw
//! call of its own: three quarters of the scene's draw calls. A decoder thread
//! puts the tiles of a block together, and a view needs about a dozen blocks.

use std::collections::HashMap;

use godot::classes::{Node2D, Texture2D};
use godot::prelude::*;

use super::{MapDrawStats, ViewGeometry};
use crate::tex_cache::GodotTextureCache;
use crate::MapGrid;

pub const BLOCK_COLS: u32 = 4;
pub const BLOCK_ROWS: u32 = 8;
const KEY_PREFIX: &str = "ground:";
/// Blocks this far outside the view (world pixels) are read ahead.
const AHEAD: f32 = 192.0;
/// Neighbouring blocks overlap by this many screen pixels, against seams.
const OVERLAP: f32 = 0.75;

/// Texture key of every block seen on this map.
#[derive(Default)]
pub struct GroundBlocks {
    map: String,
    keys: HashMap<(u32, u32), String>,
}

/// The tiles of a texture key, row by row; a hole is `None`.
pub struct GroundTiles<'a> {
    base: &'a str,
    pub cols: u32,
    names: Vec<&'a str>,
}

impl GroundTiles<'_> {
    pub fn parse(key: &str) -> Option<GroundTiles<'_>> {
        let mut lines = key.strip_prefix(KEY_PREFIX)?.split('\n');
        let base = lines.next()?;
        let cols = lines.next()?.parse().ok().filter(|cols| *cols > 0)?;
        let names: Vec<&str> = lines.collect();
        (!names.is_empty() && names.len() % cols as usize == 0).then_some(GroundTiles {
            base,
            cols,
            names,
        })
    }

    pub fn rows(&self) -> u32 {
        self.names.len() as u32 / self.cols
    }

    /// Column, row and file of each tile.
    pub fn files(&self) -> impl Iterator<Item = (u32, u32, String)> + '_ {
        self.names
            .iter()
            .enumerate()
            .filter(|(_, name)| !name.is_empty())
            .map(|(i, name)| {
                let i = i as u32;
                (
                    i % self.cols,
                    i / self.cols,
                    format!("{}/{name}.png", self.base),
                )
            })
    }
}

/// Tiles of the block at `(col, row)`: fewer at the map's right and lower edge.
fn block_size(grid: &MapGrid, (col, row): (u32, u32)) -> (u32, u32) {
    (
        (grid.tile_cols - col * BLOCK_COLS).min(BLOCK_COLS),
        (grid.tile_rows - row * BLOCK_ROWS).min(BLOCK_ROWS),
    )
}

fn block_key(grid: &MapGrid, block: (u32, u32)) -> String {
    let (cols, rows) = block_size(grid, block);
    let mut key = format!(
        "{KEY_PREFIX}{}\n{cols}",
        grid.tile_base.trim_end_matches('/')
    );
    for row in 0..rows {
        for col in 0..cols {
            key.push('\n');
            let name = grid.tile_name(block.1 * BLOCK_ROWS + row, block.0 * BLOCK_COLS + col);
            key.push_str(name.unwrap_or(""));
        }
    }
    key
}

/// Blocks touching `from..to` (world pixels), `None` when the span is off the map.
fn block_span(from: f32, to: f32, block_px: f32, tiles: u32, per_block: u32) -> Option<(u32, u32)> {
    let last = tiles.div_ceil(per_block).checked_sub(1)?;
    let first = (from / block_px).floor().max(0.0) as u32;
    let end = (to / block_px).ceil() - 1.0;
    (end >= 0.0 && first <= last).then(|| (first, (end as u32).min(last)))
}

/// Draw the blocks in view; `true` when all of them have their picture.
pub fn draw_ground(
    canvas: &mut Gd<Node2D>,
    blocks: &mut GroundBlocks,
    tex_cache: &mut GodotTextureCache,
    grid: &MapGrid,
    view: &ViewGeometry,
    (vp_w, vp_h): (f32, f32),
    stats: &mut MapDrawStats,
) -> bool {
    if blocks.map != grid.loaded_for {
        blocks.map.clone_from(&grid.loaded_for);
        blocks.keys.clear();
    }
    let cell = Vector2::new(
        (grid.world_w / grid.tile_cols as f32).max(1.0),
        (grid.world_h / grid.tile_rows as f32).max(1.0),
    );
    let block_px = Vector2::new(cell.x * BLOCK_COLS as f32, cell.y * BLOCK_ROWS as f32);
    let (cam, half_w, half_h) = (view.cam, view.half_w, view.half_h);
    let span = |margin: f32| {
        let (w, h) = (half_w + margin, half_h + margin);
        let cols = block_span(cam.x - w, cam.x + w, block_px.x, grid.tile_cols, BLOCK_COLS)?;
        let rows = block_span(cam.y - h, cam.y + h, block_px.y, grid.tile_rows, BLOCK_ROWS)?;
        Some((cols, rows))
    };
    let (Some((cols, rows)), Some((near_cols, near_rows))) = (span(0.0), span(AHEAD)) else {
        return true;
    };

    let mut all_ready = true;
    for row in rows.0..=rows.1 {
        for col in cols.0..=cols.1 {
            let key = blocks
                .keys
                .entry((col, row))
                .or_insert_with(|| block_key(grid, (col, row)));
            let size = block_size(grid, (col, row));
            let tiles = size.0 * size.1;
            stats.tiles_expected += tiles;
            let at = view.world_to_screen(
                vp_w,
                vp_h,
                glam::Vec2::new(col as f32 * block_px.x, row as f32 * block_px.y),
            );
            let rect = Rect2::from_components(
                at.x,
                at.y,
                size.0 as f32 * cell.x * view.scale + OVERLAP,
                size.1 as f32 * cell.y * view.scale + OVERLAP,
            );
            if let Some((tex, _, _)) = tex_cache.get_or_request(key) {
                let failed = tex_cache.missing_parts(key);
                stats.tiles_drawn += tiles - failed;
                stats.tiles_failed += failed;
                canvas.draw_texture_rect(&tex.upcast::<Texture2D>(), rect, false);
            } else {
                all_ready = false;
                canvas.draw_rect(rect, Color::from_rgb(0.10, 0.12, 0.09));
            }
        }
    }
    // What the next steps show, once the view itself has its ground.
    if all_ready {
        for row in near_rows.0..=near_rows.1 {
            for col in near_cols.0..=near_cols.1 {
                let key = blocks
                    .keys
                    .entry((col, row))
                    .or_insert_with(|| block_key(grid, (col, row)));
                tex_cache.prefetch(key);
            }
        }
    }
    all_ready && stats.tiles_failed == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> MapGrid {
        MapGrid {
            tile_cols: 5,
            tile_rows: 9,
            tile_base: "/png/source/tile/杭州城/".into(),
            tile_names: vec!["a".into(), "b".into()],
            tile_indices: (0..45)
                .map(|i| if i == 1 { 0 } else { 1 + i % 2 })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_block_key_names_its_tiles_row_by_row() {
        // Act
        let key = block_key(&grid(), (0, 0));
        let tiles = GroundTiles::parse(&key).unwrap();
        // Assert: the second tile is a hole.
        assert_eq!((tiles.cols, tiles.rows()), (4, 8));
        let files: Vec<_> = tiles.files().collect();
        assert_eq!(files.len(), 31);
        assert_eq!(files[0], (0, 0, "/png/source/tile/杭州城/a.png".into()));
        assert_eq!(files[1].0, 2);
    }

    #[test]
    fn the_last_block_holds_what_is_left() {
        // Act
        let key = block_key(&grid(), (1, 1));
        let tiles = GroundTiles::parse(&key).unwrap();
        // Assert
        assert_eq!((tiles.cols, tiles.rows()), (1, 1));
    }

    #[test]
    fn blocks_in_view_stay_on_the_map() {
        // Assert: five tiles make two blocks of 512 pixels.
        assert_eq!(block_span(-300.0, 600.0, 512.0, 5, 4), Some((0, 1)));
        assert_eq!(block_span(0.0, 512.0, 512.0, 5, 4), Some((0, 0)));
        assert_eq!(block_span(600.0, 9_000.0, 512.0, 5, 4), Some((1, 1)));
        assert_eq!(block_span(-900.0, -100.0, 512.0, 5, 4), None);
    }
}
