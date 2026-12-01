//! The text web client's slim per-map navigation table: only what text
//! navigation reads from a full `MapResource` — the source obstacle grid
//! (as row-major bits) and the friendly NPC placements (查找NPC). Built
//! offline from the same typed map frames the graphical client loads.

use super::{MapCoord, MapNpcBehavior, MapNpcPlacement, MapResource};

/// Why a full map resource cannot be reduced to a digest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavDigestError {
    /// A blocked cell has a negative coordinate (no grid origin is encoded).
    NegativeCell(MapCoord),
    /// The obstacle grid is too large for a static table.
    GridTooLarge { columns: u32, rows: u32 },
}

/// Grid cells above this are refused (a source map is a few thousand cells).
pub const MAX_DIGEST_CELLS: u64 = 1 << 24;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapNavDigest {
    pub map: String,
    pub cell_width: f32,
    pub cell_height: f32,
    pub columns: u32,
    pub rows: u32,
    /// Row-major obstacle bits, least-significant bit first; 1 = blocked.
    /// Cells outside `columns × rows` are passable.
    pub blocked_bits: Vec<u8>,
    /// Friendly placements in source order, first per name (查找NPC rows).
    pub npc_placements: Vec<MapNpcPlacement>,
    /// The map's static source obstacle grid (client-side `FindPath`);
    /// `None` for files compiled before it was carried.
    pub obstacles: Option<crate::navigation::source_path::SourceObstacleGrid>,
}

impl MapNavDigest {
    /// Reduce `resource` to what text navigation needs.
    pub fn from_resource(resource: &MapResource) -> Result<Self, NavDigestError> {
        if let Some(cell) = resource.blocked.iter().find(|c| c.x < 0 || c.y < 0) {
            return Err(NavDigestError::NegativeCell(*cell));
        }
        let extent = |axis: fn(&MapCoord) -> i32| {
            resource
                .blocked
                .iter()
                .map(|cell| axis(cell) as u32 + 1)
                .max()
                .unwrap_or(0)
        };
        let (columns, rows) = (extent(|c| c.x), extent(|c| c.y));
        let cells = u64::from(columns) * u64::from(rows);
        if cells > MAX_DIGEST_CELLS {
            return Err(NavDigestError::GridTooLarge { columns, rows });
        }
        let mut blocked_bits = vec![0u8; cells.div_ceil(8) as usize];
        for cell in &resource.blocked {
            let index = cell.y as usize * columns as usize + cell.x as usize;
            blocked_bits[index / 8] |= 1 << (index % 8);
        }
        let mut names = std::collections::HashSet::new();
        let npc_placements = resource
            .npc_placements
            .iter()
            .filter(|placement| placement.behavior == MapNpcBehavior::Friendly)
            .filter(|placement| names.insert(placement.name.as_str()))
            .cloned()
            .collect();
        Ok(Self {
            map: resource.map.clone(),
            cell_width: resource.cell_width,
            cell_height: resource.cell_height,
            columns,
            rows,
            blocked_bits,
            npc_placements,
            obstacles: resource.obstacles.clone(),
        })
    }

    /// Whether the obstacle cell (`x`, `y`) is blocked.
    pub fn is_blocked_cell(&self, x: i32, y: i32) -> bool {
        if x < 0 || y < 0 || x as u32 >= self.columns || y as u32 >= self.rows {
            return false;
        }
        let index = y as usize * self.columns as usize + x as usize;
        self.blocked_bits
            .get(index / 8)
            .is_some_and(|byte| byte & (1 << (index % 8)) != 0)
    }

    /// Whether the world point lies in a blocked cell.
    pub fn is_blocked(&self, (x, y): (f32, f32)) -> bool {
        if self.cell_width <= 0.0 || self.cell_height <= 0.0 {
            return false;
        }
        self.is_blocked_cell(
            (x / self.cell_width).floor() as i32,
            (y / self.cell_height).floor() as i32,
        )
    }

    /// The bit vector holds every cell of the declared grid.
    pub fn is_well_formed(&self) -> bool {
        let cells = u64::from(self.columns) * u64::from(self.rows);
        cells <= MAX_DIGEST_CELLS && self.blocked_bits.len() as u64 == cells.div_ceil(8)
    }
}

#[cfg(test)]
#[path = "nav_digest_tests.rs"]
mod tests;
