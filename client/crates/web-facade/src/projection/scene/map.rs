//! The current map for the renderer: the full typed frame (tiles, ground
//! and scene objects) and the navigation file's obstacle bits.

use super::{SceneMapGridView, SceneMapObjectView, SceneMapResourceView};
use crate::WebClient;

pub fn project_map_grid(client: &WebClient) -> Option<SceneMapGridView> {
    let map = client.game().map()?;
    Some(SceneMapGridView {
        map: map.map.clone(),
        cols: map.columns,
        rows: map.rows,
        cell_width: map.cell_width,
        cell_height: map.cell_height,
        blocked_bits: map.blocked_bits.clone(),
    })
}

fn object(o: &xlqy_core::MapSceneObject) -> Option<SceneMapObjectView> {
    (!o.sprite.is_empty() && o.x2 > o.x1 && o.y2 > o.y1).then(|| SceneMapObjectView {
        sprite: o.sprite.clone(),
        x1: o.x1,
        y1: o.y1,
        x2: o.x2,
        y2: o.y2,
        sort_y: if o.y != 0 { o.y } else { o.y2 },
        frame_count: o.frame_count,
        frame_interval: o.frame_interval,
    })
}

pub fn project_map_resource(client: &WebClient) -> Option<SceneMapResourceView> {
    let resource = client.game().scene().map_resource()?;
    Some(SceneMapResourceView {
        map: resource.map.clone(),
        world_w: resource.world_width as f32,
        world_h: resource.world_height as f32,
        tile_cols: resource.tile_columns,
        tile_rows: resource.tile_rows,
        tile_base: resource.tile_base.clone(),
        tile_names: resource.tile_names.clone(),
        tile_indices: resource
            .tile_indices
            .iter()
            .map(|&value| u32::from(value))
            .collect(),
        ground_objects: resource.ground_objects.iter().filter_map(object).collect(),
        scene_objects: resource.scene_objects.iter().filter_map(object).collect(),
    })
}
