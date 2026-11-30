//! Persistent spatial index of a map's scene and ground objects.
//!
//! A large city holds thousands of scene objects. Rebuilding a drawable for
//! every one of them each frame only to cull all but the few on screen cost
//! more than drawing. The index is built once per loaded map and answers the
//! objects whose bounds overlap a world rectangle, in ascending map order
//! (the source submission order the painter relies on for ties).

use bevy::prelude::*;

use crate::MapGrid;

/// Bucket edge in world units.
const BUCKET: f32 = 512.0;

/// World rectangle `(left, top, right, bottom)`.
pub(crate) type WorldRect = (f32, f32, f32, f32);

/// Painter bounds of a scene object: its sprite rectangle, else the source
/// actor rectangle around its anchor (`IsInCanvas`).
pub(crate) fn object_bounds(object: &xlqy_core::MapSceneObject) -> WorldRect {
    crate::scene_object_rect(object).unwrap_or_else(|| {
        let (x, y) = (object.x as f32, object.y as f32);
        (x - 160.0, y - 120.0, x + 160.0, y + 120.0)
    })
}

#[derive(Default)]
struct Buckets {
    columns: usize,
    rows: usize,
    cells: Vec<Vec<u32>>,
}

impl Buckets {
    fn span(&self, (left, top, right, bottom): WorldRect) -> Option<(usize, usize, usize, usize)> {
        if self.columns == 0 || !(left <= right && top <= bottom) {
            return None;
        }
        // Monotone clamping keeps every overlap: objects and queries beyond
        // an edge share the edge bucket.
        let clamp =
            |value: f32, limit: usize| ((value / BUCKET).floor().max(0.0) as usize).min(limit - 1);
        Some((
            clamp(left, self.columns),
            clamp(top, self.rows),
            clamp(right, self.columns),
            clamp(bottom, self.rows),
        ))
    }

    fn build<'a>(
        objects: impl Iterator<Item = &'a xlqy_core::MapSceneObject>,
        extent: Vec2,
    ) -> Self {
        let bounds = objects.map(object_bounds).collect::<Vec<_>>();
        let far = bounds
            .iter()
            .fold(extent, |far, rect| far.max(Vec2::new(rect.2, rect.3)));
        let columns = ((far.x / BUCKET).floor().max(0.0) as usize + 1).min(4096);
        let rows = ((far.y / BUCKET).floor().max(0.0) as usize + 1).min(4096);
        let mut buckets = Self {
            columns,
            rows,
            cells: vec![Vec::new(); columns * rows],
        };
        for (index, rect) in bounds.into_iter().enumerate() {
            let Some((c0, r0, c1, r1)) = buckets.span(rect) else {
                continue;
            };
            for row in r0..=r1 {
                for column in c0..=c1 {
                    buckets.cells[row * columns + column].push(index as u32);
                }
            }
        }
        buckets
    }

    fn near(&self, rect: WorldRect) -> Vec<usize> {
        let Some((c0, r0, c1, r1)) = self.span(rect) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for row in r0..=r1 {
            for column in c0..=c1 {
                found.extend(
                    self.cells[row * self.columns + column]
                        .iter()
                        .map(|&index| index as usize),
                );
            }
        }
        found.sort_unstable();
        found.dedup();
        found
    }
}

/// Buckets for the loaded map; rebuilt when the map or its objects change.
#[derive(Resource, Default)]
pub struct SceneObjectIndex {
    key: (String, usize, usize),
    scene: Buckets,
    ground: Buckets,
}

impl SceneObjectIndex {
    /// An index of `grid` (tests).
    #[cfg(test)]
    pub(crate) fn of(grid: &MapGrid) -> Self {
        let mut index = Self::default();
        index.refresh(grid);
        index
    }

    /// Rebuild only when the loaded map differs from the indexed one.
    pub(crate) fn refresh(&mut self, grid: &MapGrid) {
        let key = (
            grid.loaded_for.clone(),
            grid.obj_scene.len(),
            grid.obj_ground.len(),
        );
        if key == self.key && !self.scene.cells.is_empty() {
            return;
        }
        let extent = Vec2::new(grid.world_w.max(0.0), grid.world_h.max(0.0));
        self.scene = Buckets::build(grid.obj_scene.iter(), extent);
        self.ground = Buckets::build(grid.obj_ground.iter(), extent);
        self.key = key;
    }

    /// Scene objects whose bounds may overlap `rect`, ascending.
    pub(crate) fn scene_near(&self, rect: WorldRect) -> Vec<usize> {
        self.scene.near(rect)
    }

    /// Ground objects whose bounds may overlap `rect`, ascending.
    pub(crate) fn ground_near(&self, rect: WorldRect) -> Vec<usize> {
        self.ground.near(rect)
    }
}
