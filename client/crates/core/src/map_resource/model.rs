#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MapCoord {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MapSceneObject {
    pub sprite: String,
    pub x: i32,
    pub y: i32,
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
    pub quad: [MapCoord; 4],
    /// Source `.img` frame count; 0 or 1 is static.
    pub frame_count: u16,
    /// Source `.obj` 间隔 (`KmObj::m_Interval`).
    pub frame_interval: i32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MapNpcBehavior {
    #[default]
    Friendly,
    PassiveEnemy,
    ActiveEnemy,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MapNpcPlacement {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub behavior: MapNpcBehavior,
}

impl MapSceneObject {
    pub fn has_area(&self) -> bool {
        self.x2 > self.x1 && self.y2 > self.y1
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapResource {
    pub map: String,
    pub image: String,
    pub tile_base: String,
    pub world_width: u32,
    pub world_height: u32,
    pub tile_columns: u32,
    pub tile_rows: u32,
    pub cell_width: f32,
    pub cell_height: f32,
    pub tile_names: Vec<String>,
    pub tile_indices: Vec<u16>,
    pub ground_objects: Vec<MapSceneObject>,
    pub scene_objects: Vec<MapSceneObject>,
    pub blocked: Vec<MapCoord>,
    pub npc_placements: Vec<MapNpcPlacement>,
    /// Static source obstacle grid for client-side FindPath. `None` when the
    /// frame carries no grid or an invalid one (fail closed: the walker
    /// then asks the server for every route).
    pub obstacles: Option<crate::navigation::source_path::SourceObstacleGrid>,
}

impl MapResource {
    pub fn tile_name(&self, row: u32, column: u32) -> Option<&str> {
        if row >= self.tile_rows || column >= self.tile_columns {
            return None;
        }
        let flat = row.checked_mul(self.tile_columns)?.checked_add(column)?;
        let encoded = *self.tile_indices.get(flat as usize)?;
        encoded
            .checked_sub(1)
            .and_then(|index| self.tile_names.get(index as usize))
            .map(String::as_str)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PathResponse {
    pub request_end: MapCoord,
    pub effective_end: MapCoord,
    pub target_was_blocked: bool,
    pub waypoints: Vec<MapCoord>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionary_tiles_are_fail_closed() {
        let map = MapResource {
            tile_columns: 2,
            tile_rows: 1,
            tile_names: vec!["0003_f000".into()],
            tile_indices: vec![1, 0],
            ..Default::default()
        };
        assert_eq!(map.tile_name(0, 0), Some("0003_f000"));
        assert_eq!(map.tile_name(0, 1), None);
        assert_eq!(map.tile_name(1, 0), None);
    }

    #[test]
    fn invalid_scene_rect_has_no_area() {
        assert!(!MapSceneObject::default().has_area());
    }
}
