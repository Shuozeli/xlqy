//! Terrain/scene window of the current authoritative map.

use std::collections::HashSet;

use bevy::prelude::*;
use xlqy_core::navigation::source_path::{ObstacleClass, CELL_HEIGHT, CELL_WIDTH};
use xlqy_core::MapSceneObject;

/// local passability window around the player (real terrain + collision)
#[derive(Resource, Default)]
pub(crate) struct MapGrid {
    pub(crate) loaded_for: String,
    pub(crate) cell_w: f32,
    pub(crate) cell_h: f32,
    pub(crate) blocked: HashSet<(i32, i32)>,
    pub(crate) fetching: bool,
    pub(crate) img: String,
    pub(crate) world_w: f32,
    pub(crate) world_h: f32,
    pub(crate) tile_cols: u32,
    pub(crate) tile_rows: u32,
    pub(crate) tile_names: Vec<String>,
    pub(crate) tile_indices: Vec<u16>,
    pub(crate) tile_base: String,
    pub(crate) obj_ground: Vec<MapSceneObject>,
    pub(crate) obj_scene: Vec<MapSceneObject>,
    pub(crate) npc_placements: Vec<xlqy_core::MapNpcPlacement>,
    /// The map's static source obstacle grid (client-side FindPath).
    pub(crate) obstacles: Option<xlqy_core::navigation::source_path::SourceObstacleGrid>,
}
impl MapGrid {
    /// Begin loading a different authoritative map without painting the
    /// previous map under the new world identity.  The async response will
    /// repopulate every field through `MAP_INBOX`.
    pub(crate) fn begin_fetch(&mut self, map: &str) -> bool {
        if map.is_empty() || self.loaded_for == map || self.fetching {
            return false;
        }
        *self = Self {
            fetching: true,
            ..Default::default()
        };
        true
    }

    /// Replace the window with a loaded typed map resource; `url` resolves
    /// its image references against the asset origin.
    pub(crate) fn apply_resource(&mut self, v: xlqy_core::MapResource, url: impl Fn(&str) -> String) {
        self.cell_w = v.cell_width.max(1.0);
        self.cell_h = v.cell_height.max(1.0);
        self.loaded_for = v.map;
        self.img = url(&v.image);
        self.world_w = v.world_width as f32;
        self.world_h = v.world_height as f32;
        self.tile_cols = v.tile_columns;
        self.tile_rows = v.tile_rows;
        self.tile_base = url(&v.tile_base);
        self.tile_names = v.tile_names;
        self.tile_indices = v.tile_indices;
        self.obj_ground = v.ground_objects;
        self.obj_scene = v.scene_objects;
        self.npc_placements = v.npc_placements;
        self.blocked = v.blocked.into_iter().map(|cell| (cell.x, cell.y)).collect();
        self.obstacles = v.obstacles;
        self.fetching = false;
    }

    pub(crate) fn is_blocked(&self, wx: f32, wy: f32) -> bool {
        if self.cell_w <= 0.0 {
            return false;
        }
        let c = (
            (wx / self.cell_w).floor() as i32,
            (wy / self.cell_h).floor() as i32,
        );
        self.blocked.contains(&c)
    }

    /// Source `GetObst` from the grid the server checks too. Outside the map
    /// is an obstacle; before the map has loaded, only the server can tell.
    pub(crate) fn obstacle_class(&self, x: i32, y: i32) -> ObstacleClass {
        let Some(grid) = &self.obstacles else {
            return ObstacleClass::Passable;
        };
        let col = x.div_euclid(i32::from(CELL_WIDTH)) as isize;
        let row = y.div_euclid(i32::from(CELL_HEIGHT)) as isize;
        grid.cell(col, row).unwrap_or(ObstacleClass::MapObstacle)
    }

    pub(crate) fn tile_name(&self, row: u32, column: u32) -> Option<&str> {
        let flat = row.checked_mul(self.tile_cols)?.checked_add(column)?;
        let encoded = *self.tile_indices.get(flat as usize)?;
        encoded
            .checked_sub(1)
            .and_then(|index| self.tile_names.get(index as usize))
            .map(String::as_str)
    }
}
