//! A coarse alpha map of an actor atlas: one bit per 4 x 4 pixel block that
//! holds any visible pixel. The atlas pixels leave the CPU once uploaded, so
//! the map is what later frames read to find a cell's visible box.

use bevy::math::{Rect, Vec2};

const BLOCK: u32 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AlphaBlocks {
    columns: u32,
    rows: u32,
    bits: Vec<u64>,
}

impl AlphaBlocks {
    /// The map of an RGBA8 image; `None` for a short or empty buffer.
    pub(crate) fn from_rgba(data: &[u8], width: u32, height: u32) -> Option<Self> {
        let (w, h) = (width as usize, height as usize);
        if w == 0 || h == 0 || data.len() < w * h * 4 {
            return None;
        }
        let columns = width.div_ceil(BLOCK);
        let rows = height.div_ceil(BLOCK);
        let mut blocks = Self {
            columns,
            rows,
            bits: vec![0; (columns as usize * rows as usize).div_ceil(64)],
        };
        let block = BLOCK as usize;
        for row in 0..rows as usize {
            let lines = row * block..((row + 1) * block).min(h);
            for column in 0..columns as usize {
                let pixels = column * block..((column + 1) * block).min(w);
                let visible = lines.clone().any(|y| {
                    let line = &data[(y * w + pixels.start) * 4..(y * w + pixels.end) * 4];
                    line.chunks_exact(4).any(|pixel| pixel[3] != 0)
                });
                if visible {
                    blocks.set(column as u32, row as u32);
                }
            }
        }
        Some(blocks)
    }

    fn index(&self, column: u32, row: u32) -> usize {
        row as usize * self.columns as usize + column as usize
    }

    fn set(&mut self, column: u32, row: u32) {
        let index = self.index(column, row);
        self.bits[index / 64] |= 1 << (index % 64);
    }

    fn get(&self, column: u32, row: u32) -> bool {
        let index = self.index(column, row);
        self.bits[index / 64] & (1 << (index % 64)) != 0
    }

    /// The visible part of `rect` (texture pixels): the box of its visible
    /// blocks, clipped to `rect`. `None` when the area is fully transparent.
    pub(crate) fn visible_in(&self, rect: Rect) -> Option<Rect> {
        let limit = Vec2::new((self.columns * BLOCK) as f32, (self.rows * BLOCK) as f32);
        let rect = rect.intersect(Rect::from_corners(Vec2::ZERO, limit));
        if rect.is_empty() {
            return None;
        }
        let first = (rect.min / BLOCK as f32).floor();
        let last = (rect.max / BLOCK as f32).ceil();
        let (mut low, mut high) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for row in first.y as u32..last.y as u32 {
            for column in first.x as u32..last.x as u32 {
                if self.get(column, row) {
                    let corner = Vec2::new(column as f32, row as f32) * BLOCK as f32;
                    low = low.min(corner);
                    high = high.max(corner + BLOCK as f32);
                }
            }
        }
        (low.x <= high.x).then(|| Rect::from_corners(low, high).intersect(rect))
    }
}
