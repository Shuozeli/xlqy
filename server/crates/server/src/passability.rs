//! Source-derived map collision and authoritative movement validation.
//!
//! The Windows `KsMapObst` format is a headerless little-endian `WORD` grid.
//! Cells are 64 world units wide and 32 world units high:
//!
//! ```text
//! index = x / 64 + (y / 32) * cols
//! ```
//!
//! `MAP_OBST` is always blocked. `LOW_OBST` is blocked on foot and passable
//! while mounted. Unknown maps fail closed in a production-loaded registry.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{Context, Result};
use rand::Rng;
use serde::Deserialize;

mod assistant_destination;
mod client_obstacles;
mod client_traps;
mod source_route_step;

pub const CELL_WIDTH: u16 = 64;
pub const CELL_HEIGHT: u16 = 32;
/// Source `KmMapObst::SetObjObst` writes this only to the on-foot grid.
pub const NPC_OBST: u16 = 65_533;
pub const LOW_OBST: u16 = 65_534;
pub const MAP_OBST: u16 = 65_535;
const SOURCE_PATH_MAX_LENGTH: usize = 1_000;
// The selected Hangzhou obstacle grid alone contains 264,000 cells. The old
// 32k scratch-change ceiling could exhaust the search before reaching a city
// gate and then misreport a mid-route cell as the effective destination.
// Keep the source expansion/backtrace order, but size the reusable scratch
// budget for the largest selected production maps.
const SOURCE_PATH_MAX_CHANGE: usize = 1_000_000;

const SOURCE_EXPAND_A: [(isize, isize); 8] = [
    (0, -1),
    (0, 1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (-1, -1),
    (1, 1),
    (1, -1),
];
const SOURCE_EXPAND_B: [(isize, isize); 8] = [
    (0, -1),
    (0, 1),
    (-1, 0),
    (1, 0),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];
const SOURCE_BACKTRACE: [(isize, isize); 8] = [
    (0, -1),
    (0, 1),
    (-1, 0),
    (1, 0),
    (-1, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
];

/// One source path result. Waypoints exclude the starting cell and are always
/// the original 64x32 cell centres emitted by `KmMapPath`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcePath {
    pub waypoints: Vec<(u16, u16)>,
    pub effective_end: (u16, u16),
    pub target_was_blocked: bool,
}

/// One connection's live, source-visible actor occupancy at a path decision.
/// These cells overlay the immutable `.obs` grid only while walking; the
/// source's separate mounted/flying grid never receives `NPC_OBST` writes.
#[derive(Debug, Clone, Default)]
pub(crate) struct SourceNpcOccupancy {
    cells: HashSet<(u16, u16)>,
}

impl SourceNpcOccupancy {
    pub(crate) fn mark(&mut self, x: u16, y: u16) {
        self.cells.insert((x / CELL_WIDTH, y / CELL_HEIGHT));
    }

    fn contains(&self, cell: PathCell) -> bool {
        let (Ok(col), Ok(row)) = (u16::try_from(cell.col), u16::try_from(cell.row)) else {
            return false;
        };
        self.cells.contains(&(col, row))
    }

    pub(crate) fn contains_point(&self, x: u16, y: u16) -> bool {
        self.cells.contains(&(x / CELL_WIDTH, y / CELL_HEIGHT))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PathCell {
    col: isize,
    row: isize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollisionClass {
    Passable,
    LowObstacle,
    MapObstacle,
}

impl CollisionClass {
    fn from_source(value: u16) -> Result<Self> {
        match value {
            0 => Ok(Self::Passable),
            LOW_OBST => Ok(Self::LowObstacle),
            MAP_OBST => Ok(Self::MapObstacle),
            _ => anyhow::bail!("unsupported static obstacle value {value}"),
        }
    }

    pub fn is_passable(self, mounted: bool) -> bool {
        match self {
            Self::Passable => true,
            Self::LowObstacle => mounted,
            Self::MapObstacle => false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PassGrid {
    pub cols: usize,
    pub rows: usize,
    values: Vec<u16>,
    city_quad: SourceCityQuad,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct SourcePoint {
    x: i32,
    y: i32,
}

/// Exact `KmQuad::Sort`/point `Compare` representation used by
/// `RandomNpcPos` to keep random populations outside city ground.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct SourceCityQuad {
    // 0=top, 1=left, 2=bottom, 3=right after source sorting.
    vertices: [SourcePoint; 4],
}

impl SourceCityQuad {
    fn new(source: [[i32; 2]; 4]) -> Self {
        let raw = source.map(|point| SourcePoint {
            x: point[0],
            y: point[1],
        });
        let mut top = raw[0];
        let mut left = raw[0];
        let mut bottom = raw[0];
        let mut right = raw[0];
        for point in raw.iter().copied().skip(1) {
            if top.y > point.y {
                top = point;
            }
            if bottom.y < point.y {
                bottom = point;
            }
            if left.x > point.x {
                left = point;
            }
            if right.x < point.x {
                right = point;
            }
        }
        Self {
            vertices: [top, left, bottom, right],
        }
    }

    fn cross_gt(a: SourcePoint, b: SourcePoint) -> bool {
        // The selected server is a 32-bit Windows build. Preserve its signed
        // integer multiplication behavior instead of silently widening the
        // edge comparison.
        a.x.wrapping_mul(b.y) > b.x.wrapping_mul(a.y)
    }

    fn contains(self, x: u16, y: u16) -> bool {
        let x = i32::from(x);
        let y = i32::from(y);
        let [top, left, bottom, right] = self.vertices;
        if y < top.y || y > bottom.y {
            return false;
        }
        if x < left.x {
            return false;
        }
        if x > right.x {
            return false;
        }
        let relative = self.vertices.map(|point| SourcePoint {
            x: point.x - x,
            y: point.y - y,
        });
        if Self::cross_gt(relative[0], relative[1]) {
            return false;
        }
        if Self::cross_gt(relative[1], relative[2]) {
            return false;
        }
        if Self::cross_gt(relative[2], relative[3]) {
            return false;
        }
        if Self::cross_gt(relative[3], relative[0]) {
            return false;
        }
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceNpcPosition {
    pub x: u16,
    pub y: u16,
    pub direction: u8,
}

impl PassGrid {
    pub fn from_source_bytes(cols: usize, rows: usize, raw: &[u8]) -> Result<Self> {
        let expected = cols
            .checked_mul(rows)
            .and_then(|cells| cells.checked_mul(2))
            .context("obstacle dimensions overflow")?;
        if raw.len() != expected {
            anyhow::bail!("obstacle grid has {} bytes, expected {expected}", raw.len());
        }

        let mut values = Vec::with_capacity(cols * rows);
        for chunk in raw.chunks_exact(2) {
            let value = u16::from_le_bytes([chunk[0], chunk[1]]);
            CollisionClass::from_source(value)?;
            values.push(value);
        }
        Ok(Self {
            cols,
            rows,
            values,
            city_quad: SourceCityQuad::default(),
        })
    }

    #[cfg(test)]
    fn from_values(cols: usize, rows: usize, values: Vec<u16>) -> Self {
        assert_eq!(values.len(), cols * rows);
        for value in &values {
            CollisionClass::from_source(*value).unwrap();
        }
        Self {
            cols,
            rows,
            values,
            city_quad: SourceCityQuad::default(),
        }
    }

    pub fn collision_at(&self, world_x: u16, world_y: u16) -> CollisionClass {
        let col = usize::from(world_x / CELL_WIDTH);
        let row = usize::from(world_y / CELL_HEIGHT);
        self.collision_cell(col as isize, row as isize)
            .unwrap_or(CollisionClass::MapObstacle)
    }

    fn collision_cell(&self, col: isize, row: isize) -> Option<CollisionClass> {
        if col < 0 || row < 0 {
            return None;
        }
        let col = col as usize;
        let row = row as usize;
        if col >= self.cols || row >= self.rows {
            return None;
        }
        CollisionClass::from_source(self.values[row * self.cols + col]).ok()
    }

    pub fn is_passable(&self, world_x: u16, world_y: u16, mounted: bool) -> bool {
        self.collision_at(world_x, world_y).is_passable(mounted)
    }

    pub fn nearest_passable_point(
        &self,
        world_x: u16,
        world_y: u16,
        mounted: bool,
    ) -> Option<(u16, u16)> {
        self.values
            .iter()
            .enumerate()
            .filter_map(|(index, value)| {
                let class = CollisionClass::from_source(*value).ok()?;
                if !class.is_passable(mounted) {
                    return None;
                }
                let col = index % self.cols;
                let row = index / self.cols;
                let x = col
                    .checked_mul(usize::from(CELL_WIDTH))?
                    .checked_add(usize::from(CELL_WIDTH / 2))?;
                let y = row
                    .checked_mul(usize::from(CELL_HEIGHT))?
                    .checked_add(usize::from(CELL_HEIGHT / 2))?;
                let x = u16::try_from(x).ok()?;
                let y = u16::try_from(y).ok()?;
                let dx = i64::from(x) - i64::from(world_x);
                let dy = i64::from(y) - i64::from(world_y);
                Some((dx * dx + dy * dy, x, y))
            })
            .min_by_key(|(distance, _, _)| *distance)
            .map(|(_, x, y)| (x, y))
    }

    /// Whether a walker at (`world_x`, `world_y`) can go anywhere: the cell
    /// is passable and the source FindPath's 8-neighbour expansion over
    /// passable cells not held by a standing actor (`occupancy`, on foot
    /// only) reaches at least `min_cells` cells. A two-cell pocket whose only
    /// exit is a shopkeeper's cell is passable but not open.
    pub(crate) fn is_open_point(
        &self,
        world_x: u16,
        world_y: u16,
        mounted: bool,
        occupancy: &SourceNpcOccupancy,
        min_cells: usize,
    ) -> bool {
        let col = usize::from(world_x / CELL_WIDTH);
        let row = usize::from(world_y / CELL_HEIGHT);
        self.open_region_at_least(col, row, mounted, occupancy, min_cells)
    }

    fn walkable_cell(
        &self,
        col: isize,
        row: isize,
        mounted: bool,
        occupancy: &SourceNpcOccupancy,
    ) -> bool {
        self.collision_cell(col, row)
            .is_some_and(|class| class.is_passable(mounted))
            && (mounted || !occupancy.contains(PathCell { col, row }))
    }

    fn open_region_at_least(
        &self,
        col: usize,
        row: usize,
        mounted: bool,
        occupancy: &SourceNpcOccupancy,
        min_cells: usize,
    ) -> bool {
        let (col, row) = (col as isize, row as isize);
        if !self
            .collision_cell(col, row)
            .is_some_and(|class| class.is_passable(mounted))
        {
            return false;
        }
        let mut seen = HashSet::from([(col, row)]);
        let mut frontier = vec![(col, row)];
        while let Some((c, r)) = frontier.pop() {
            if seen.len() >= min_cells {
                return true;
            }
            for (dc, dr) in [
                (0, -1),
                (0, 1),
                (-1, 0),
                (1, 0),
                (-1, -1),
                (1, 1),
                (1, -1),
                (-1, 1),
            ] {
                let next = (c + dc, r + dr);
                if !seen.contains(&next) && self.walkable_cell(next.0, next.1, mounted, occupancy) {
                    seen.insert(next);
                    frontier.push(next);
                }
            }
        }
        seen.len() >= min_cells
    }

    /// The nearest cell centre that is passable and open (`is_open_point`),
    /// for repairing a saved or revived position; `None` when the grid has
    /// no open region of that size (tiny test grids).
    pub(crate) fn nearest_open_point(
        &self,
        world_x: u16,
        world_y: u16,
        mounted: bool,
        occupancy: &SourceNpcOccupancy,
        min_cells: usize,
    ) -> Option<(u16, u16)> {
        let mut candidates: Vec<(i64, usize, usize)> = self
            .values
            .iter()
            .enumerate()
            .filter_map(|(index, value)| {
                let class = CollisionClass::from_source(*value).ok()?;
                if !class.is_passable(mounted) {
                    return None;
                }
                let (col, row) = (index % self.cols, index / self.cols);
                let (x, y) = Self::cell_centre(col, row)?;
                let dx = i64::from(x) - i64::from(world_x);
                let dy = i64::from(y) - i64::from(world_y);
                Some((dx * dx + dy * dy, col, row))
            })
            .collect();
        candidates.sort_unstable();
        candidates
            .iter()
            .find(|(_, col, row)| {
                !occupancy.contains(PathCell {
                    col: *col as isize,
                    row: *row as isize,
                }) && self.open_region_at_least(*col, *row, mounted, occupancy, min_cells)
            })
            .and_then(|(_, col, row)| Self::cell_centre(*col, *row))
    }

    fn cell_centre(col: usize, row: usize) -> Option<(u16, u16)> {
        let x = col
            .checked_mul(usize::from(CELL_WIDTH))?
            .checked_add(usize::from(CELL_WIDTH / 2))?;
        let y = row
            .checked_mul(usize::from(CELL_HEIGHT))?
            .checked_add(usize::from(CELL_HEIGHT / 2))?;
        Some((u16::try_from(x).ok()?, u16::try_from(y).ok()?))
    }

    /// Test every obstacle cell crossed by a straight movement segment.
    ///
    /// This grid traversal prevents a forged large movement step from jumping
    /// over a wall even when its destination cell is otherwise passable.
    pub fn is_segment_passable(
        &self,
        start_x: u16,
        start_y: u16,
        dest_x: u16,
        dest_y: u16,
        mounted: bool,
    ) -> bool {
        self.check_segment((start_x, start_y), (dest_x, dest_y), mounted, false)
    }

    fn check_segment(
        &self,
        (start_x, start_y): (u16, u16),
        (dest_x, dest_y): (u16, u16),
        mounted: bool,
        leaving_source_origin: bool,
    ) -> bool {
        let mut col = (start_x / CELL_WIDTH) as isize;
        let mut row = (start_y / CELL_HEIGHT) as isize;
        let end_col = (dest_x / CELL_WIDTH) as isize;
        let end_row = (dest_y / CELL_HEIGHT) as isize;

        let cell_passable = |col: isize, row: isize| {
            self.collision_cell(col, row)
                .is_some_and(|class| class.is_passable(mounted))
        };
        if self.collision_cell(col, row).is_none()
            || (!leaving_source_origin && !cell_passable(col, row))
        {
            return false;
        }
        if col == end_col && row == end_row {
            return true;
        }

        let dx = f64::from(dest_x) - f64::from(start_x);
        let dy = f64::from(dest_y) - f64::from(start_y);
        let step_x: isize = dx.signum() as isize;
        let step_y: isize = dy.signum() as isize;
        let t_delta_x = if dx == 0.0 {
            f64::INFINITY
        } else {
            f64::from(CELL_WIDTH) / dx.abs()
        };
        let t_delta_y = if dy == 0.0 {
            f64::INFINITY
        } else {
            f64::from(CELL_HEIGHT) / dy.abs()
        };
        let next_x = if step_x > 0 {
            (col + 1) as f64 * f64::from(CELL_WIDTH)
        } else {
            col as f64 * f64::from(CELL_WIDTH)
        };
        let next_y = if step_y > 0 {
            (row + 1) as f64 * f64::from(CELL_HEIGHT)
        } else {
            row as f64 * f64::from(CELL_HEIGHT)
        };
        let mut t_max_x = if dx == 0.0 {
            f64::INFINITY
        } else {
            (next_x - f64::from(start_x)) / dx
        };
        let mut t_max_y = if dy == 0.0 {
            f64::INFINITY
        } else {
            (next_y - f64::from(start_y)) / dy
        };

        while col != end_col || row != end_row {
            // A destination exactly on a boundary belongs to the cell chosen
            // by integer division. Avoid stepping the other axis at t=1 and
            // overshooting that authoritative endpoint while moving left/up.
            if t_max_x.min(t_max_y) >= 1.0 {
                col = end_col;
                row = end_row;
            } else if t_max_x < t_max_y {
                col += step_x;
                t_max_x += t_delta_x;
            } else if t_max_y < t_max_x {
                row += step_y;
                t_max_y += t_delta_y;
            } else {
                // The original pathfinder permits an eight-directional step,
                // so an exact grid-corner crossing enters the diagonal cell.
                col += step_x;
                row += step_y;
                t_max_x += t_delta_x;
                t_max_y += t_delta_y;
            }
            if !cell_passable(col, row) {
                return false;
            }
        }
        true
    }

    /// The source pathfinder seeds a blocked starting cell, and OnRun checks
    /// the next waypoint. This exception is only for a server-generated route
    /// (NPC or assistant) toward an adjacent passable waypoint, never raw player input.
    fn source_route_step_passable(
        &self,
        start: (u16, u16),
        next: (u16, u16),
        waypoint: (u16, u16),
        flying: bool,
    ) -> bool {
        if !self.is_passable(waypoint.0, waypoint.1, flying)
            || next.0 < start.0.min(waypoint.0)
            || next.0 > start.0.max(waypoint.0)
            || next.1 < start.1.min(waypoint.1)
            || next.1 > start.1.max(waypoint.1)
        {
            return false;
        }
        // Source eight-direction paths check the next node, not either
        // orthogonal cell touched on the way. An off-centre actor can briefly
        // enter one of those cells at the corner, including while escaping a
        // blocked origin seeded by `KmMapPath::FillDistMap`. The waypoint above
        // must be passable; this exception additionally requires an adjacent
        // source cell centre and an exact OnRun step.
        if source_route_step::is_source_diagonal_step(start, next, waypoint) {
            return true;
        }
        if self.is_passable(start.0, start.1, flying) {
            return self.check_segment(start, next, flying, false);
        }
        let dc = (start.0 / CELL_WIDTH).abs_diff(waypoint.0 / CELL_WIDTH);
        let dr = (start.1 / CELL_HEIGHT).abs_diff(waypoint.1 / CELL_HEIGHT);
        if dc > 1 || dr > 1 || (dc == 0 && dr == 0) {
            return false;
        }
        self.check_segment(start, next, flying, true)
    }

    /// Port of the selected client's `KmMapPath::FindPath`.
    ///
    /// This intentionally retains the alternating A/B neighbor order, the
    /// source backtrace ties, both fixed search limits, diagonal corner steps,
    /// and the endpoint fallback used for blocked or disconnected targets.
    pub fn find_source_path(
        &self,
        start_x: u16,
        start_y: u16,
        end_x: u16,
        end_y: u16,
        mounted: bool,
    ) -> Option<SourcePath> {
        self.find_source_path_with_occupancy(
            start_x,
            start_y,
            end_x,
            end_y,
            mounted,
            &SourceNpcOccupancy::default(),
        )
    }

    pub(crate) fn find_source_path_with_occupancy(
        &self,
        start_x: u16,
        start_y: u16,
        end_x: u16,
        end_y: u16,
        mounted: bool,
        occupancy: &SourceNpcOccupancy,
    ) -> Option<SourcePath> {
        PATHFINDER_SCRATCH.with(|cell| {
            if let Ok(mut scratch) = cell.try_borrow_mut() {
                let path = SourcePathfinder::new(self, mounted, occupancy, &mut scratch)
                    .find(start_x, start_y, end_x, end_y);
                path
            } else {
                let mut scratch = PathfinderScratch::default();
                let path = SourcePathfinder::new(self, mounted, occupancy, &mut scratch)
                    .find(start_x, start_y, end_x, end_y);
                path
            }
        })
    }

    fn random_source_npc_position(&self, rng: &mut impl Rng) -> Option<SourceNpcPosition> {
        let width = u32::try_from(self.cols)
            .ok()?
            .checked_mul(u32::from(CELL_WIDTH))?;
        let height = u32::try_from(self.rows)
            .ok()?
            .checked_mul(u32::from(CELL_HEIGHT))?;
        let max_x = width.checked_sub(128)?;
        let max_y = height.checked_sub(128)?;
        if max_x < 128 || max_y < 128 {
            return None;
        }

        // The source loops until it finds a point. Production grids contain
        // ample valid cells; retain a high fail-closed guard so corrupt input
        // cannot hang the world timer forever.
        let attempts = self
            .cols
            .saturating_mul(self.rows)
            .saturating_mul(2)
            .max(100_000);
        for _ in 0..attempts {
            let raw_x = rng.gen_range(128..=max_x);
            let raw_y = rng.gen_range(128..=max_y);
            let x = raw_x - raw_x % u32::from(CELL_WIDTH) + u32::from(CELL_WIDTH / 2);
            let y = raw_y - raw_y % u32::from(CELL_HEIGHT) + u32::from(CELL_HEIGHT / 2);
            let x = u16::try_from(x).ok()?;
            let y = u16::try_from(y).ok()?;
            if self.city_quad.contains(x, y) || !self.is_passable(x, y, false) {
                continue;
            }
            return Some(SourceNpcPosition {
                x,
                y,
                direction: rng.gen_range(0..=7),
            });
        }
        None
    }

    fn random_source_skill_position(
        &self,
        origin_x: u16,
        origin_y: u16,
        skill_level: u8,
        rng: &mut impl Rng,
    ) -> Option<(u16, u16)> {
        let map_width = i32::try_from(self.cols)
            .ok()?
            .checked_mul(i32::from(CELL_WIDTH))?;
        let map_height = i32::try_from(self.rows)
            .ok()?
            .checked_mul(i32::from(CELL_HEIGHT))?;
        if map_width < 10 || map_height < 10 {
            return None;
        }
        let width = 640_i32.checked_add(i32::from(skill_level))?;
        let height = 480_i32.checked_add(i32::from(skill_level))?;
        let min_x = i32::from(origin_x).checked_sub(width)?;
        let max_x = i32::from(origin_x).checked_add(width)?;
        let min_y = i32::from(origin_y).checked_sub(height)?;
        let max_y = i32::from(origin_y).checked_add(height)?;

        // The source repeats until `GetObst` returns zero. Keep the same
        // random/clamp/snap order, with a fail-closed guard for corrupt or
        // fully blocked grids.
        let attempts = self
            .cols
            .saturating_mul(self.rows)
            .saturating_mul(2)
            .max(100_000);
        for _ in 0..attempts {
            let raw_x = rng.gen_range(min_x..=max_x).clamp(10, map_width);
            let raw_y = rng.gen_range(min_y..=max_y).clamp(10, map_height);
            let snapped_x = raw_x - raw_x % i32::from(CELL_WIDTH) + i32::from(CELL_WIDTH / 2);
            let snapped_y = raw_y - raw_y % i32::from(CELL_HEIGHT) + i32::from(CELL_HEIGHT / 2);
            let Ok(x) = u16::try_from(snapped_x) else {
                continue;
            };
            let Ok(y) = u16::try_from(snapped_y) else {
                continue;
            };
            if self.collision_at(x, y) == CollisionClass::Passable {
                return Some((x, y));
            }
        }
        None
    }
}

#[derive(Default)]
struct PathfinderScratch {
    distances: Vec<u16>,
    changed: Vec<usize>,
}

impl PathfinderScratch {
    fn prepare(&mut self, len: usize) {
        if self.distances.len() < len {
            self.distances.resize(len, 0);
        }
        debug_assert!(self.changed.is_empty());
    }

    fn restore_changes(&mut self) {
        while let Some(index) = self.changed.pop() {
            self.distances[index] = 0;
        }
    }
}

thread_local! {
    static PATHFINDER_SCRATCH: std::cell::RefCell<PathfinderScratch> =
        std::cell::RefCell::new(PathfinderScratch::default());
}

struct SourcePathfinder<'a, 's> {
    grid: &'a PassGrid,
    mounted: bool,
    occupancy: &'a SourceNpcOccupancy,
    temporarily_cleared_end: Option<PathCell>,
    /// Thread-local distance/changed scratch; prepared lazily by `allocate`.
    scratch: &'s mut PathfinderScratch,
    /// Cells which end a search besides its requested end
    /// (`find_into_reach`), and the one which ended it.
    goals: Vec<PathCell>,
    reached: Option<PathCell>,
}

impl Drop for SourcePathfinder<'_, '_> {
    fn drop(&mut self) {
        self.scratch.restore_changes();
    }
}

impl<'a, 's> SourcePathfinder<'a, 's> {
    fn new(
        grid: &'a PassGrid,
        mounted: bool,
        occupancy: &'a SourceNpcOccupancy,
        scratch: &'s mut PathfinderScratch,
    ) -> Self {
        Self {
            grid,
            mounted,
            occupancy,
            temporarily_cleared_end: None,
            scratch,
            goals: Vec::new(),
            reached: None,
        }
    }

    fn allocate(&mut self) {
        self.scratch.prepare(self.grid.cols * self.grid.rows);
    }

    fn index(&self, cell: PathCell) -> Option<usize> {
        if cell.col < 0 || cell.row < 0 {
            return None;
        }
        let col = usize::try_from(cell.col).ok()?;
        let row = usize::try_from(cell.row).ok()?;
        (col < self.grid.cols && row < self.grid.rows).then_some(row * self.grid.cols + col)
    }

    fn obstacle_value(&self, cell: PathCell) -> i32 {
        let Some(class) = self.grid.collision_cell(cell.col, cell.row) else {
            return -1;
        };
        match class {
            CollisionClass::Passable
                if !self.mounted
                    && self.temporarily_cleared_end != Some(cell)
                    && self.occupancy.contains(cell) =>
            {
                i32::from(NPC_OBST)
            }
            CollisionClass::Passable => 0,
            CollisionClass::LowObstacle if self.mounted => 0,
            CollisionClass::LowObstacle => i32::from(LOW_OBST),
            CollisionClass::MapObstacle => i32::from(MAP_OBST),
        }
    }

    fn distance(&self, cell: PathCell) -> i32 {
        let Some(index) = self.index(cell) else {
            return -1;
        };
        let distance = self.scratch.distances[index];
        if distance == 0 {
            self.obstacle_value(cell)
        } else {
            i32::from(distance)
        }
    }

    fn set_distance(&mut self, cell: PathCell, value: u16) -> bool {
        let Some(index) = self.index(cell) else {
            return false;
        };
        if self.scratch.changed.len() >= SOURCE_PATH_MAX_CHANGE {
            return false;
        }
        self.scratch.distances[index] = value;
        self.scratch.changed.push(index);
        true
    }

    fn clear_distance(&mut self, cell: PathCell) {
        if let Some(index) = self.index(cell) {
            self.scratch.distances[index] = 0;
        }
    }

    fn restore_changes(&mut self) {
        self.scratch.restore_changes();
    }

    fn expand(
        &mut self,
        point: PathCell,
        next: &mut Vec<PathCell>,
        order: &[(isize, isize); 8],
        distance: u16,
        end: PathCell,
    ) -> bool {
        for (dx, dy) in order {
            let candidate = PathCell {
                col: point.col + dx,
                row: point.row + dy,
            };
            if self.distance(candidate) != 0 {
                continue;
            }
            self.set_distance(candidate, distance.saturating_add(1));
            if next.len() < SOURCE_PATH_MAX_LENGTH {
                next.push(candidate);
            }
            if candidate == end || self.goals.contains(&candidate) {
                self.reached = Some(candidate);
                return true;
            }
            if next.len() >= SOURCE_PATH_MAX_LENGTH {
                return false;
            }
        }
        false
    }

    fn fill(&mut self, start: PathCell, end: PathCell) -> Option<u16> {
        let mut a = vec![start];
        let mut b = Vec::new();
        let mut distance = 1_u16;
        self.set_distance(start, 1);
        loop {
            if self.scratch.changed.len() >= SOURCE_PATH_MAX_CHANGE
                || a.len() >= SOURCE_PATH_MAX_LENGTH
                || a.is_empty()
            {
                break;
            }
            b.clear();
            for point in a.iter().copied() {
                if self.expand(point, &mut b, &SOURCE_EXPAND_A, distance, end) {
                    return Some(distance);
                }
            }
            distance = distance.saturating_add(1);

            if self.scratch.changed.len() >= SOURCE_PATH_MAX_CHANGE
                || b.len() >= SOURCE_PATH_MAX_LENGTH
                || b.is_empty()
            {
                break;
            }
            a.clear();
            for point in b.iter().copied() {
                if self.expand(point, &mut a, &SOURCE_EXPAND_B, distance, end) {
                    return Some(distance);
                }
            }
            distance = distance.saturating_add(1);
        }
        None
    }

    fn plot_route(&self, start: PathCell, end: PathCell, count: u16) -> Option<Vec<PathCell>> {
        let mut reverse = vec![end];
        let mut current = end;
        let mut reached_start = false;
        for _ in 0..=count {
            let mut best = i32::from(LOW_OBST) - 1;
            let mut predecessor = None;
            for (dx, dy) in SOURCE_BACKTRACE {
                let candidate = PathCell {
                    col: current.col + dx,
                    row: current.row + dy,
                };
                let value = self.distance(candidate);
                if value > 0 && value < best {
                    best = value;
                    predecessor = Some(candidate);
                }
            }
            let predecessor = predecessor?;
            current = predecessor;
            reverse.push(predecessor);
            if current == start {
                reached_start = true;
                break;
            }
        }
        if !reached_start {
            return None;
        }
        reverse.reverse();
        // The source transport caps one reply at 1,000 cells. Backtrace all
        // the way to the requested start before applying that cap; truncating
        // while walking backwards returns the suffix near the destination,
        // which is unreachable from a distant caller and repeats forever on
        // retry. Exclude the already-confirmed start cell and return the first
        // reachable segment instead.
        reverse.remove(0);
        reverse.truncate(SOURCE_PATH_MAX_LENGTH);
        Some(reverse)
    }

    fn nearest_end(&self, start: PathCell, mut end: PathCell) -> PathCell {
        loop {
            end.col += (start.col - end.col).signum();
            end.row += (start.row - end.row).signum();
            if self.distance(end) == 0 || end == start {
                return end;
            }
        }
    }

    fn distance_map_end(&self, start: PathCell, mut end: PathCell) -> PathCell {
        loop {
            end.col += (start.col - end.col).signum();
            end.row += (start.row - end.row).signum();
            let value = self.distance(end);
            if (value > 0 && value < i32::from(LOW_OBST) - 1) || end == start {
                return end;
            }
        }
    }

    /// Every cell around `target` is blocked and an actor stands on at least
    /// one of them: the heroes around a boss, not only terrain, close it off.
    fn surrounded_by_actors(&self, target: PathCell) -> bool {
        let mut by_actor = false;
        for (dx, dy) in SOURCE_BACKTRACE {
            match self.obstacle_value(PathCell {
                col: target.col + dx,
                row: target.row + dy,
            }) {
                0 => return false,
                value => by_actor |= value == i32::from(NPC_OBST),
            }
        }
        by_actor
    }

    /// Whether `find` can only refuse an occupied cell, decided without
    /// searching the map. It refuses a route of one step (source
    /// `EndObst && m_Length == 1`): the target stands next to the hero, or it
    /// is surrounded and the straight line on which `find` then falls back has
    /// its first free cell next to the hero, or none.
    fn refused_by_actors(&self, start: PathCell, end: PathCell) -> bool {
        let one_step =
            |cell: PathCell| (start.col - cell.col).abs() <= 1 && (start.row - cell.row).abs() <= 1;
        if one_step(end) {
            return true;
        }
        if !self.surrounded_by_actors(end) {
            return false;
        }
        let mut cell = end;
        loop {
            cell.col += (start.col - cell.col).signum();
            cell.row += (start.row - cell.row).signum();
            if cell == start || self.obstacle_value(cell) == 0 {
                return one_step(cell);
            }
        }
    }

    /// Departure from `KmMapPath::FindPath`, which runs toward the target's own
    /// cell and, when a full ring of heroes closes it off, stops wherever the
    /// straight line leaves the ring, even where the attack does not reach: a
    /// hero with a short weapon then stood there without hitting. Run to the
    /// nearest free cell instead from which the target is within reach and in
    /// sight. `None` when the target is not surrounded or no such cell is free.
    fn find_into_reach(
        &mut self,
        start: (u16, u16),
        target: (u16, u16),
        reach: (u16, u16),
        in_sight: impl Fn((u16, u16)) -> bool,
    ) -> Option<SourcePath> {
        let start = Self::cell_at(start)?;
        let target_cell = Self::cell_at(target)?;
        self.index(start)?;
        if start == target_cell || !self.surrounded_by_actors(target_cell) {
            return None;
        }
        let cols = isize::try_from(reach.0 / CELL_WIDTH).ok()? + 1;
        let rows = isize::try_from(reach.1 / CELL_HEIGHT).ok()? + 1;
        for row in -rows..=rows {
            for col in -cols..=cols {
                let cell = PathCell {
                    col: target_cell.col + col,
                    row: target_cell.row + row,
                };
                if self.obstacle_value(cell) == 0
                    && Self::world_center(cell).is_some_and(|(x, y)| {
                        x.abs_diff(target.0) <= reach.0
                            && y.abs_diff(target.1) <= reach.1
                            && in_sight((x, y))
                    })
                {
                    self.goals.push(cell);
                }
            }
        }
        if self.goals.is_empty() {
            return None;
        }
        self.allocate();
        let distance = self.fill(start, start)?;
        let end = self.reached?;
        let waypoints = self
            .plot_route(start, end, distance)?
            .into_iter()
            .map(Self::world_center)
            .collect::<Option<Vec<_>>>()?;
        Some(SourcePath {
            effective_end: waypoints.last().copied()?,
            waypoints,
            target_was_blocked: true,
        })
    }

    fn cell_at((x, y): (u16, u16)) -> Option<PathCell> {
        Some(PathCell {
            col: isize::try_from(x / CELL_WIDTH).ok()?,
            row: isize::try_from(y / CELL_HEIGHT).ok()?,
        })
    }

    fn world_center(cell: PathCell) -> Option<(u16, u16)> {
        let col = u32::try_from(cell.col).ok()?;
        let row = u32::try_from(cell.row).ok()?;
        let x = col
            .checked_mul(u32::from(CELL_WIDTH))?
            .checked_add(u32::from(CELL_WIDTH / 2))?;
        let y = row
            .checked_mul(u32::from(CELL_HEIGHT))?
            .checked_add(u32::from(CELL_HEIGHT / 2))?;
        Some((u16::try_from(x).ok()?, u16::try_from(y).ok()?))
    }

    fn find(&mut self, start_x: u16, start_y: u16, end_x: u16, end_y: u16) -> Option<SourcePath> {
        let start = Self::cell_at((start_x, start_y))?;
        let requested_end = Self::cell_at((end_x, end_y))?;
        self.index(start)?;
        self.index(requested_end)?;
        let end_obstacle = self.obstacle_value(requested_end);
        // A waiting assistant asks this once per second beside its monster.
        if start == requested_end
            || (end_obstacle == i32::from(NPC_OBST) && self.refused_by_actors(start, requested_end))
        {
            return None;
        }
        self.search(start, requested_end)
    }

    /// `KmMapPath::FindPath`.
    fn search(&mut self, start: PathCell, requested_end: PathCell) -> Option<SourcePath> {
        let end_obstacle = self.obstacle_value(requested_end);
        self.allocate();
        let mut end = if end_obstacle >= i32::from(LOW_OBST) {
            self.nearest_end(start, requested_end)
        } else {
            // KmMapPath::FindPath temporarily sets a low/NPC-occupied target
            // cell to zero, but rejects an occupied one-step route below.
            self.temporarily_cleared_end = Some(requested_end);
            requested_end
        };

        loop {
            self.restore_changes();
            if start == end {
                return None;
            }
            if let Some(distance) = self.fill(start, end) {
                let cells = self.plot_route(start, end, distance)?;
                self.restore_changes();
                if (end_obstacle != 0 && cells.len() == 1) || cells.is_empty() {
                    return None;
                }
                let waypoints = cells
                    .into_iter()
                    .map(Self::world_center)
                    .collect::<Option<Vec<_>>>()?;
                let effective_end = waypoints.last().copied()?;
                return Some(SourcePath {
                    waypoints,
                    effective_end,
                    target_was_blocked: end_obstacle != 0,
                });
            }

            self.clear_distance(start);
            if end_obstacle < i32::from(LOW_OBST) {
                self.clear_distance(end);
            }
            end = self.distance_map_end(start, end);
            self.restore_changes();
            self.temporarily_cleared_end = None;
        }
    }
}

#[derive(Debug, Deserialize)]
struct ObstacleCatalogue {
    maps: Vec<ObstacleRecord>,
}

#[derive(Debug, Deserialize)]
struct ObstacleRecord {
    name: String,
    cols: usize,
    rows: usize,
    byte_length: usize,
    file: String,
    #[serde(default)]
    city_quad: [[i32; 2]; 4],
}

/// Server-wide source passability registry.
pub struct PassabilityMap {
    grids: HashMap<String, PassGrid>,
    /// Only assistant CheckObst uses these nine patch-selected client grids.
    /// None means their complete 92-map source replay failed validation.
    client_obstacle_overrides: Option<HashMap<String, PassGrid>>,
    /// An entry exists only when the selected client's `.map` trap definition
    /// was validated. Missing data disables assistant acquisition for that map.
    client_traps: HashMap<String, Vec<client_traps::SourceTrapQuad>>,
    fail_closed: bool,
}

impl PassabilityMap {
    pub fn new() -> Self {
        Self {
            grids: HashMap::new(),
            client_obstacle_overrides: None,
            client_traps: HashMap::new(),
            fail_closed: true,
        }
    }

    /// Terrain lookup. Private dungeon instances share the source grid of
    /// their base map (`小比武场@tower:1` uses `小比武场`).
    fn grid(&self, map_name: &str) -> Option<&PassGrid> {
        self.grids
            .get(xlqy3_shared::map_key::base_map_name(map_name))
    }

    #[cfg(test)]
    pub fn map_count(&self) -> usize {
        self.grids.len()
    }

    /// Production code (the basic-attack repeat reach check) needs it too.
    pub fn contains_map(&self, map_name: &str) -> bool {
        self.grid(map_name).is_some()
    }

    /// Map size in world pixels (`cols * 64 x rows * 32`), the extent the
    /// client camera clamps against. Validated against the selected client's
    /// `.map` dimensions at load (`client_traps`).
    pub fn world_size(&self, map_name: &str) -> Option<crate::world::MapPixelSize> {
        let grid = self.grid(map_name)?;
        Some(crate::world::MapPixelSize {
            width: u32::try_from(grid.cols.checked_mul(usize::from(CELL_WIDTH))?).ok()?,
            height: u32::try_from(grid.rows.checked_mul(usize::from(CELL_HEIGHT))?).ok()?,
        })
    }

    pub fn collision_at(&self, map_name: &str, x: u16, y: u16) -> CollisionClass {
        self.grid(map_name)
            .map(|grid| grid.collision_at(x, y))
            .unwrap_or(CollisionClass::MapObstacle)
    }

    pub fn is_passable(&self, map_name: &str, x: u16, y: u16, mounted: bool) -> bool {
        match self.grid(map_name) {
            Some(grid) => grid.is_passable(x, y, mounted),
            None => !self.fail_closed,
        }
    }

    pub fn is_segment_passable(
        &self,
        map_name: &str,
        start_x: u16,
        start_y: u16,
        dest_x: u16,
        dest_y: u16,
        mounted: bool,
    ) -> bool {
        match self.grid(map_name) {
            Some(grid) => grid.is_segment_passable(start_x, start_y, dest_x, dest_y, mounted),
            None => !self.fail_closed,
        }
    }

    /// Selected client's `KmMapTrap::Get` (`KmNpc::OnRun` at a path point):
    /// the first `.map` trap in source order whose quad contains the point.
    /// Returns the script the client would name in `NM_RUN_SCRIPT`, which the
    /// server's `RecvRunScript` runs (GameMain.cpp:8354-8387). Server `.map`
    /// regions only feed `SpcInTrap`.
    /// Private instances use the exact map key here, so base-map traps
    /// (exits and scripted triggers) never fire inside an instance.
    pub fn client_trap_script_at(&self, map_name: &str, x: u16, y: u16) -> Option<&str> {
        self.client_traps
            .get(map_name)?
            .iter()
            .find(|trap| trap.contains(x, y))
            .map(client_traps::SourceTrapQuad::script)
            .filter(|script| !script.is_empty())
    }

    /// Selected client's `KmNpc::CheckObst` for assistant acquisition. Source
    /// samples every eight isometric-distance units before the endpoint and
    /// rejects `MAP_OBST` or a client `.map` trap quad, but not `LOW_OBST`.
    pub fn is_source_assistant_attack_line_clear(
        &self,
        map_name: &str,
        start_x: u16,
        start_y: u16,
        target_x: u16,
        target_y: u16,
    ) -> bool {
        let base = xlqy3_shared::map_key::base_map_name(map_name);
        let (Some(server_grid), Some(overrides), Some(traps)) = (
            self.grid(map_name),
            self.client_obstacle_overrides.as_ref(),
            self.client_traps.get(base),
        ) else {
            return false;
        };
        let grid = overrides.get(base).unwrap_or(server_grid);
        let dx = i64::from(target_x) - i64::from(start_x);
        let dy = i64::from(target_y) - i64::from(start_y);
        let distance = ((dx * dx + 4 * dy * dy) as f64).sqrt() as i64;
        if distance <= 0 {
            return false;
        }
        let cos_x = dx * 1_000 / distance;
        let cos_y = dy * 1_000 / distance;
        (0..distance).step_by(8).all(|step| {
            let x = i64::from(start_x) + step * cos_x / 1_000;
            let y = i64::from(start_y) + step * cos_y / 1_000;
            let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) else {
                return false;
            };
            grid.collision_at(x, y) != CollisionClass::MapObstacle
                && !traps.iter().any(|trap| trap.contains(x, y))
        })
    }

    pub fn nearest_passable_point(
        &self,
        map_name: &str,
        x: u16,
        y: u16,
        mounted: bool,
    ) -> Option<(u16, u16)> {
        self.grid(map_name)?.nearest_passable_point(x, y, mounted)
    }

    /// `PassGrid::is_open_point` on `map_name`; a map without a grid counts
    /// as open (nothing to repair against).
    pub(crate) fn is_open_point(
        &self,
        map_name: &str,
        x: u16,
        y: u16,
        mounted: bool,
        occupancy: &SourceNpcOccupancy,
        min_cells: usize,
    ) -> bool {
        self.grid(map_name)
            .is_none_or(|grid| grid.is_open_point(x, y, mounted, occupancy, min_cells))
    }

    /// `PassGrid::nearest_open_point` on `map_name`.
    pub(crate) fn nearest_open_point(
        &self,
        map_name: &str,
        x: u16,
        y: u16,
        mounted: bool,
        occupancy: &SourceNpcOccupancy,
        min_cells: usize,
    ) -> Option<(u16, u16)> {
        self.grid(map_name)?
            .nearest_open_point(x, y, mounted, occupancy, min_cells)
    }

    pub(crate) fn is_source_route_step_passable(
        &self,
        map_name: &str,
        start: (u16, u16),
        next: (u16, u16),
        waypoint: (u16, u16),
        flying: bool,
    ) -> bool {
        self.grid(map_name)
            .is_some_and(|grid| grid.source_route_step_passable(start, next, waypoint, flying))
    }

    pub fn find_source_path(
        &self,
        map_name: &str,
        start_x: u16,
        start_y: u16,
        end_x: u16,
        end_y: u16,
        mounted: bool,
    ) -> Option<SourcePath> {
        self.grid(map_name)?
            .find_source_path(start_x, start_y, end_x, end_y, mounted)
    }

    pub(crate) fn find_source_path_with_occupancy(
        &self,
        map_name: &str,
        start_x: u16,
        start_y: u16,
        end_x: u16,
        end_y: u16,
        mounted: bool,
        occupancy: &SourceNpcOccupancy,
    ) -> Option<SourcePath> {
        self.grid(map_name)?
            .find_source_path_with_occupancy(start_x, start_y, end_x, end_y, mounted, occupancy)
    }

    /// Route of a walking hero to the nearest free cell from which a target
    /// surrounded by other actors is within `reach`.
    pub(crate) fn find_path_into_reach(
        &self,
        map_name: &str,
        start: (u16, u16),
        target: (u16, u16),
        reach: (u16, u16),
        occupancy: &SourceNpcOccupancy,
    ) -> Option<SourcePath> {
        let grid = self.grid(map_name)?;
        let line_clear = |(x, y)| self.is_source_assistant_attack_line_clear(map_name, x, y, target.0, target.1);
        PATHFINDER_SCRATCH.with(|cell| {
            if let Ok(mut scratch) = cell.try_borrow_mut() {
                let path = SourcePathfinder::new(grid, false, occupancy, &mut scratch)
                    .find_into_reach(start, target, reach, line_clear);
                path
            } else {
                let mut scratch = PathfinderScratch::default();
                let path = SourcePathfinder::new(grid, false, occupancy, &mut scratch)
                    .find_into_reach(start, target, reach, line_clear);
                path
            }
        })
    }

    pub fn random_source_npc_position(
        &self,
        map_name: &str,
        rng: &mut impl Rng,
    ) -> Option<SourceNpcPosition> {
        self.grid(map_name)?.random_source_npc_position(rng)
    }

    /// Selected `FUNC_RANDOM` enhancement relocation. Unlike ordinary
    /// movement, both source obstacle values are blocked and only the sampled
    /// destination cell is tested.
    pub fn random_source_skill_position(
        &self,
        map_name: &str,
        origin_x: u16,
        origin_y: u16,
        skill_level: u8,
        rng: &mut impl Rng,
    ) -> Option<(u16, u16)> {
        self.grid(map_name)?
            .random_source_skill_position(origin_x, origin_y, skill_level, rng)
    }

    pub fn source_city_contains(&self, map_name: &str, x: u16, y: u16) -> bool {
        self.grid(map_name)
            .is_some_and(|grid| grid.city_quad.contains(x, y))
    }

    pub fn load(data_dir: &Path) -> Self {
        let mut result = Self::new();
        let root = data_dir.join("maps").join("obstacles");
        let catalogue_path = root.join("catalogue.json");
        match load_catalogue(&catalogue_path, &root) {
            Ok(grids) => {
                match client_obstacles::load(&catalogue_path, &grids) {
                    Ok(overrides) => {
                        tracing::info!(
                            "Passability: {} patch-selected client obstacle overrides loaded for assistant CheckObst",
                            overrides.len()
                        );
                        result.client_obstacle_overrides = Some(overrides);
                    }
                    Err(error) => {
                        tracing::error!(
                            "Assistant acquisition disabled because client obstacles failed to load: {error:#}"
                        );
                    }
                }
                let client_trap_path = data_dir
                    .join("maps")
                    .join("client_traps")
                    .join("catalogue.json");
                match client_traps::load(&client_trap_path, &grids) {
                    Ok(traps) => {
                        result.client_traps = traps;
                        tracing::info!(
                            "Passability: {} selected-client trap maps loaded",
                            result.client_traps.len()
                        );
                    }
                    Err(error) => {
                        // Ordinary movement still uses the validated obstacle
                        // grids; assistant acquisition cannot infer a clear
                        // attack line without the matching client trap data.
                        tracing::error!(
                            "Assistant acquisition disabled because client traps failed to load: {error:#}"
                        );
                    }
                }
                result.grids = grids;
                tracing::info!(
                    "Passability: {} source obstacle grids loaded",
                    result.grids.len()
                );
            }
            Err(error) => {
                // Keep fail-closed mode: missing collision data must never
                // silently turn production maps into all-passable maps.
                tracing::error!(
                    "Passability disabled movement because source grids failed to load: {error:#}"
                );
            }
        }
        result
    }

    #[cfg(test)]
    fn insert(&mut self, name: &str, grid: PassGrid) {
        self.grids.insert(name.to_string(), grid);
        self.client_obstacle_overrides
            .get_or_insert_with(HashMap::new);
        self.client_traps.insert(name.to_string(), Vec::new());
    }

    #[cfg(test)]
    pub(crate) fn insert_test_map(
        &mut self,
        name: &str,
        cols: usize,
        rows: usize,
        values: Vec<u16>,
    ) {
        self.insert(name, PassGrid::from_values(cols, rows, values));
    }

    /// Append one selected-client `.map` trap to a test map.
    #[cfg(test)]
    pub(crate) fn insert_test_client_trap(
        &mut self,
        name: &str,
        quad: [[i32; 2]; 4],
        script: &str,
    ) {
        self.client_traps
            .entry(name.to_string())
            .or_default()
            .push(client_traps::SourceTrapQuad::new(quad, script));
    }

    #[cfg(test)]
    pub(crate) fn insert_test_map_with_city(
        &mut self,
        name: &str,
        cols: usize,
        rows: usize,
        values: Vec<u16>,
        city_quad: [[i32; 2]; 4],
    ) {
        let mut grid = PassGrid::from_values(cols, rows, values);
        grid.city_quad = SourceCityQuad::new(city_quad);
        self.insert(name, grid);
    }
}

fn load_catalogue(path: &Path, root: &Path) -> Result<HashMap<String, PassGrid>> {
    let raw = std::fs::read(path)
        .with_context(|| format!("read obstacle catalogue {}", path.display()))?;
    let catalogue: ObstacleCatalogue = serde_json::from_slice(&raw)
        .with_context(|| format!("parse obstacle catalogue {}", path.display()))?;
    if catalogue.maps.is_empty() {
        anyhow::bail!("obstacle catalogue contains no maps");
    }

    let mut grids = HashMap::with_capacity(catalogue.maps.len());
    for record in catalogue.maps {
        let relative = Path::new(&record.file);
        let file_name = relative
            .file_name()
            .context("obstacle record has no filename")?;
        let source = root.join(file_name);
        let bytes = std::fs::read(&source)
            .with_context(|| format!("read obstacle grid {}", source.display()))?;
        if bytes.len() != record.byte_length {
            anyhow::bail!(
                "{} has {} bytes, catalogue requires {}",
                source.display(),
                bytes.len(),
                record.byte_length
            );
        }
        let mut grid = PassGrid::from_source_bytes(record.cols, record.rows, &bytes)
            .with_context(|| format!("decode obstacle grid {}", source.display()))?;
        grid.city_quad = SourceCityQuad::new(record.city_quad);
        if grids.insert(record.name.clone(), grid).is_some() {
            anyhow::bail!("duplicate obstacle map {}", record.name);
        }
    }
    Ok(grids)
}

/// Validate the source's independent X/Y checkpoint bounds and every obstacle
/// cell crossed by the movement segment.
#[cfg(test)]
pub fn validate_move(
    passability: &PassabilityMap,
    map_name: &str,
    cur_x: u16,
    cur_y: u16,
    dest_x: u16,
    dest_y: u16,
    max_step_x: u16,
    max_step_y: u16,
    mounted: bool,
) -> (u16, u16, bool) {
    if cur_x.abs_diff(dest_x) > max_step_x || cur_y.abs_diff(dest_y) > max_step_y {
        return (cur_x, cur_y, false);
    }
    if !passability.is_segment_passable(map_name, cur_x, cur_y, dest_x, dest_y, mounted) {
        return (cur_x, cur_y, false);
    }
    (dest_x, dest_y, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    fn test_map(values: Vec<u16>) -> PassabilityMap {
        let mut maps = PassabilityMap::new();
        maps.insert("test", PassGrid::from_values(5, 3, values));
        maps
    }

    fn center(col: u16, row: u16) -> (u16, u16) {
        (
            col * CELL_WIDTH + CELL_WIDTH / 2,
            row * CELL_HEIGHT + CELL_HEIGHT / 2,
        )
    }

    #[test]
    fn source_word_grid_distinguishes_wall_and_low_obstacle() {
        let mut values = vec![0; 15];
        values[1] = LOW_OBST;
        values[2] = MAP_OBST;
        let map = test_map(values);

        assert!(map.is_passable("test", 10, 10, false));
        assert!(!map.is_passable("test", 70, 10, false));
        assert!(map.is_passable("test", 70, 10, true));
        assert!(!map.is_passable("test", 130, 10, false));
        assert!(!map.is_passable("test", 130, 10, true));
    }

    #[test]
    fn out_of_bounds_and_unknown_maps_fail_closed() {
        let map = test_map(vec![0; 15]);
        assert!(!map.is_passable("test", u16::MAX, u16::MAX, false));
        assert!(!map.is_passable("missing", 10, 10, true));
    }

    #[test]
    fn blocked_spawn_relocates_to_nearest_allowed_cell_center() {
        let map = test_map(vec![
            MAP_OBST, LOW_OBST, MAP_OBST, 0, MAP_OBST, MAP_OBST, MAP_OBST, MAP_OBST, MAP_OBST,
            MAP_OBST, MAP_OBST, MAP_OBST, MAP_OBST, MAP_OBST, MAP_OBST,
        ]);

        assert_eq!(
            map.nearest_passable_point("test", 32, 16, false),
            Some((224, 16))
        );
        assert_eq!(
            map.nearest_passable_point("test", 32, 16, true),
            Some((96, 16))
        );
        assert_eq!(map.nearest_passable_point("missing", 32, 16, true), None);
    }

    #[test]
    fn movement_cannot_jump_over_wall() {
        let mut values = vec![0; 15];
        values[2] = MAP_OBST;
        let map = test_map(values);

        // The 128-unit checkpoint starts in column 1, crosses the blocked
        // column 2, and ends in otherwise-passable column 3.
        let result = validate_move(&map, "test", 96, 16, 224, 16, 128, 64, true);
        assert_eq!(result, (96, 16, false));
    }

    #[test]
    fn low_obstacle_segment_requires_mount() {
        let mut values = vec![0; 15];
        values[1] = LOW_OBST;
        let map = test_map(values);

        assert_eq!(
            validate_move(&map, "test", 32, 16, 96, 16, 128, 64, false),
            (32, 16, false)
        );
        assert_eq!(
            validate_move(&map, "test", 32, 16, 96, 16, 128, 64, true),
            (96, 16, true)
        );
    }

    #[test]
    fn source_city_quad_uses_the_windows_edge_comparisons() {
        let mut map = PassabilityMap::new();
        map.insert_test_map_with_city(
            "city",
            16,
            32,
            vec![0; 16 * 32],
            [[320, 128], [128, 320], [320, 512], [512, 320]],
        );

        assert!(map.source_city_contains("city", 320, 320));
        assert!(map.source_city_contains("city", 320, 128));
        assert!(map.source_city_contains("city", 128, 320));
        assert!(!map.source_city_contains("city", 96, 320));
        assert!(!map.source_city_contains("city", 320, 544));
    }

    #[test]
    fn random_npc_position_is_centered_passable_and_outside_city() {
        let mut map = PassabilityMap::new();
        map.insert_test_map_with_city(
            "city",
            16,
            32,
            vec![0; 16 * 32],
            [[320, 128], [128, 320], [320, 512], [512, 320]],
        );
        let mut rng = rand::rngs::StdRng::seed_from_u64(0x584c_5159);

        for _ in 0..64 {
            let position = map
                .random_source_npc_position("city", &mut rng)
                .expect("source random NPC position");
            assert_eq!(position.x % CELL_WIDTH, CELL_WIDTH / 2);
            assert_eq!(position.y % CELL_HEIGHT, CELL_HEIGHT / 2);
            assert!(map.is_passable("city", position.x, position.y, false));
            assert!(!map.source_city_contains("city", position.x, position.y));
            assert!(position.direction < 8);
        }
    }

    #[test]
    fn random_skill_position_uses_source_nearby_bounds_and_blocks_water() {
        let mut values = vec![0; 32 * 64];
        values[16 * 32 + 16] = LOW_OBST;
        values[17 * 32 + 16] = MAP_OBST;
        let map = PassGrid::from_values(32, 64, values);
        let mut rng = rand::rngs::StdRng::seed_from_u64(0x4655_4e43);

        for _ in 0..128 {
            let (x, y) = map
                .random_source_skill_position(1_000, 1_000, 10, &mut rng)
                .expect("source random-skill destination");
            assert_eq!(x % CELL_WIDTH, CELL_WIDTH / 2);
            assert_eq!(y % CELL_HEIGHT, CELL_HEIGHT / 2);
            assert!(x.abs_diff(1_000) <= 682);
            assert!(y.abs_diff(1_000) <= 506);
            assert_eq!(map.collision_at(x, y), CollisionClass::Passable);
        }
    }

    #[test]
    fn source_pathfinder_retains_neighbor_and_backtrace_ties() {
        let grid = PassGrid::from_values(8, 8, vec![0; 64]);
        let start = center(1, 1);
        let end = center(5, 3);
        let path = grid
            .find_source_path(start.0, start.1, end.0, end.1, false)
            .expect("source route");
        assert_eq!(
            path.waypoints,
            vec![center(2, 2), center(3, 3), center(4, 3), center(5, 3)]
        );
        assert_eq!(path.effective_end, end);
        assert!(!path.target_was_blocked);
    }

    #[test]
    fn source_pathfinder_long_route_returns_reachable_prefixes() {
        // Keep the synthetic world coordinates inside u16 while still forcing
        // the source pathfinder to split a route longer than 1,000 cells.
        let grid = PassGrid::from_values(1, 1_205, vec![0; 1_205]);
        let start = center(0, 0);
        let end = center(0, 1_200);
        let first = grid
            .find_source_path(start.0, start.1, end.0, end.1, false)
            .expect("first long-route segment");
        assert_eq!(first.waypoints.len(), SOURCE_PATH_MAX_LENGTH);
        assert_eq!(first.waypoints[0], center(0, 1));
        assert_eq!(first.effective_end, center(0, 1_000));

        let second = grid
            .find_source_path(
                first.effective_end.0,
                first.effective_end.1,
                end.0,
                end.1,
                false,
            )
            .expect("second long-route segment");
        assert_eq!(second.waypoints[0], center(0, 1_001));
        assert_eq!(second.effective_end, end);
    }

    #[test]
    fn source_pathfinder_falls_back_at_walls_and_disconnected_regions() {
        let mut blocked_target = vec![0; 49];
        blocked_target[5 + 5 * 7] = MAP_OBST;
        let grid = PassGrid::from_values(7, 7, blocked_target);
        let path = grid
            .find_source_path(
                center(1, 1).0,
                center(1, 1).1,
                center(5, 5).0,
                center(5, 5).1,
                false,
            )
            .expect("blocked endpoint fallback");
        assert_eq!(path.effective_end, center(4, 4));
        assert_eq!(
            path.waypoints,
            vec![center(2, 2), center(3, 3), center(4, 4)]
        );
        assert!(path.target_was_blocked);

        let mut barrier = vec![0; 35];
        for row in 0..5 {
            barrier[3 + row * 7] = MAP_OBST;
        }
        let grid = PassGrid::from_values(7, 5, barrier);
        let path = grid
            .find_source_path(
                center(1, 2).0,
                center(1, 2).1,
                center(5, 2).0,
                center(5, 2).1,
                false,
            )
            .expect("disconnected endpoint fallback");
        assert_eq!(path.effective_end, center(2, 2));
        assert_eq!(path.waypoints, vec![center(2, 2)]);
        assert!(!path.target_was_blocked);
    }

    #[test]
    fn source_pathfinder_only_opens_low_obstacles_for_mounted_movers() {
        let mut values = vec![0; 35];
        values[4 + 2 * 7] = LOW_OBST;
        let grid = PassGrid::from_values(7, 5, values);
        let start = center(1, 2);
        let end = center(4, 2);
        let walking = grid
            .find_source_path(start.0, start.1, end.0, end.1, false)
            .expect("walking fallback");
        let mounted = grid
            .find_source_path(start.0, start.1, end.0, end.1, true)
            .expect("mounted route");
        assert_eq!(walking.effective_end, center(3, 2));
        assert_eq!(walking.waypoints, vec![center(2, 2), center(3, 2)]);
        assert_eq!(mounted.effective_end, end);
        assert_eq!(
            mounted.waypoints,
            vec![center(2, 2), center(3, 2), center(4, 2)]
        );
    }

    #[test]
    fn source_npc_occupancy_changes_the_live_corridor_route_when_actor_vacates() {
        // Arrange: a standing NPC occupies the only on-foot route. The source
        // pathfinder may still approach the nearest reachable cell.
        let grid = PassGrid::from_values(7, 1, vec![0; 7]);
        let start = center(0, 0);
        let end = center(6, 0);
        let mut occupied = SourceNpcOccupancy::default();
        occupied.mark(center(3, 0).0, center(3, 0).1);

        // Act: find once while the NPC stands, then with a fresh vacated view.
        let blocked = grid
            .find_source_path_with_occupancy(start.0, start.1, end.0, end.1, false, &occupied)
            .expect("approach occupied corridor");
        let vacated = grid
            .find_source_path_with_occupancy(
                start.0,
                start.1,
                end.0,
                end.1,
                false,
                &SourceNpcOccupancy::default(),
            )
            .expect("full vacated route");

        // Assert: identical player/target coordinates are insufficient to
        // reuse an earlier path failure after live occupancy changes.
        assert_eq!(blocked.effective_end, center(2, 0));
        assert_eq!(vacated.effective_end, end);
        assert_eq!(vacated.waypoints.len(), 6);
    }

    #[test]
    fn source_occupied_target_is_temporarily_opened_but_adjacent_run_is_rejected() {
        // Arrange: NPC_OBST is below LOW_OBST, so the source clears that
        // requested endpoint for its search and restores it afterwards.
        let grid = PassGrid::from_values(5, 1, vec![0; 5]);
        let start = center(0, 0);
        let target = center(2, 0);
        let mut occupied = SourceNpcOccupancy::default();
        occupied.mark(start.0, start.1);
        occupied.mark(target.0, target.1);

        // Act
        let approach = grid
            .find_source_path_with_occupancy(start.0, start.1, target.0, target.1, false, &occupied)
            .expect("non-adjacent occupied target");
        let adjacent = center(1, 0);
        let mut adjacent_occupied = SourceNpcOccupancy::default();
        adjacent_occupied.mark(adjacent.0, adjacent.1);
        let one_step = grid.find_source_path_with_occupancy(
            start.0,
            start.1,
            adjacent.0,
            adjacent.1,
            false,
            &adjacent_occupied,
        );

        // Assert: `KmMapPath::FindPath` rejects `EndObst && m_Length == 1`.
        assert_eq!(approach.effective_end, target);
        assert!(approach.target_was_blocked);
        assert_eq!(approach.waypoints, vec![adjacent, target]);
        assert!(one_step.is_none());
    }

    #[test]
    fn a_refusal_without_a_search_is_the_one_the_source_search_gives() {
        // Arrange: random walls, crowds and rings around an occupied target.
        let mut rng = rand::rngs::StdRng::seed_from_u64(0x21_7a);
        let (mut without_search, mut after_search) = (0, 0);
        for _ in 0..4_000 {
            let density = rng.gen_range(0..7);
            let values = (0..12 * 12)
                .map(|_| {
                    if rng.gen_range(0..20) < density {
                        MAP_OBST
                    } else {
                        0
                    }
                })
                .collect::<Vec<_>>();
            let grid = PassGrid::from_values(12, 12, values);
            let mut cell = || (rng.gen_range(0..12_u16), rng.gen_range(0..12_u16));
            let (start, target) = (cell(), cell());
            let mut occupied = SourceNpcOccupancy::default();
            for (col, row) in (0..density * 3).map(|_| cell()).chain([start, target]) {
                occupied.mark(center(col, row).0, center(col, row).1);
            }
            if density > 2 {
                for (dx, dy) in SOURCE_BACKTRACE {
                    if let (Some(col), Some(row)) = (
                        target.0.checked_add_signed(dx as i16),
                        target.1.checked_add_signed(dy as i16),
                    ) {
                        occupied.mark(center(col, row).0, center(col, row).1);
                    }
                }
            }
            let cell_of = |(col, row): (u16, u16)| PathCell {
                col: col as isize,
                row: row as isize,
            };
            if start == target
                || grid.collision_at(center(target.0, target.1).0, center(target.0, target.1).1)
                    != CollisionClass::Passable
            {
                continue;
            }

            // Act
            let mut scratch = PathfinderScratch::default();
            let refused = SourcePathfinder::new(&grid, false, &occupied, &mut scratch)
                .refused_by_actors(cell_of(start), cell_of(target));
            let searched = SourcePathfinder::new(&grid, false, &occupied, &mut scratch)
                .search(cell_of(start), cell_of(target));

            // Assert: the short cut never takes a route away.
            assert!(!refused || searched.is_none(), "{start:?} {target:?}");
            without_search += u32::from(refused);
            after_search += u32::from(!refused && searched.is_none());
        }
        assert!(without_search > 500, "{without_search}");
        eprintln!("refused at once {without_search}, after a search {after_search}");
    }

    /// The real obstacle data of the map of 幽冥鹰王.
    fn boss_map() -> PassabilityMap {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        PassabilityMap::load(&data)
    }

    const BOSS_MAP: &str = "花雨洞二层";
    /// Reach of a short weapon skill such as 释家/武道/001.
    const SHORT_REACH: (u16, u16) = (128, 64);

    fn ring(target: (u16, u16), free: usize) -> SourceNpcOccupancy {
        let (col, row) = (target.0 / CELL_WIDTH, target.1 / CELL_HEIGHT);
        let mut occupied = SourceNpcOccupancy::default();
        occupied.mark(target.0, target.1);
        for (dx, dy) in SOURCE_BACKTRACE.into_iter().skip(free) {
            let (x, y) = center(
                col.checked_add_signed(dx as i16).unwrap(),
                row.checked_add_signed(dy as i16).unwrap(),
            );
            occupied.mark(x, y);
        }
        occupied
    }

    #[test]
    fn behind_a_full_ring_the_route_ends_where_the_weapon_reaches() {
        // Arrange: heroes come from every side to a boss standing anywhere in
        // its cell, all eight cells around it taken.
        let maps = boss_map();
        for (dx, dy) in [(0, 0), (20, 8), (-20, -8), (31, -15), (-32, 15)] {
            let (x, y) = center(87, 131);
            let target = (x.saturating_add_signed(dx), y.saturating_add_signed(dy));
            let occupied = ring(target, 0);
            for (col, row) in [
                (80, 131),
                (95, 131),
                (87, 121),
                (87, 141),
                (80, 124),
                (95, 139),
            ] {
                let start = center(col, row);

                // Act
                let path = maps
                    .find_path_into_reach(BOSS_MAP, start, target, SHORT_REACH, &occupied)
                    .expect("a free place in reach");

                // Assert
                let end = path.effective_end;
                assert!(
                    end.0.abs_diff(target.0) <= SHORT_REACH.0
                        && end.1.abs_diff(target.1) <= SHORT_REACH.1,
                    "{start:?} -> {end:?}, boss {target:?}"
                );
                let mut from = start;
                for &(x, y) in &path.waypoints {
                    assert!(!occupied.contains_point(x, y), "through a hero at {x},{y}");
                    assert!(maps.is_passable(BOSS_MAP, x, y, false), "wall at {x},{y}");
                    assert!(
                        from.0.abs_diff(x) <= CELL_WIDTH && from.1.abs_diff(y) <= CELL_HEIGHT,
                        "jump to {x},{y}"
                    );
                    from = (x, y);
                }
            }
        }
    }

    #[test]
    fn a_target_with_a_free_side_keeps_the_source_route() {
        // Arrange
        let maps = boss_map();
        let target = center(87, 131);

        // Act
        let path = maps.find_path_into_reach(
            BOSS_MAP,
            center(80, 131),
            target,
            SHORT_REACH,
            &ring(target, 1),
        );

        // Assert
        assert!(path.is_none());
    }

    #[test]
    fn a_target_without_a_free_place_in_reach_gives_no_route() {
        // Arrange: a second ring stands around the first.
        let maps = boss_map();
        let target = center(87, 131);
        let mut occupied = ring(target, 0);
        for col in 84..=90 {
            for row in 128..=134 {
                let (x, y) = center(col, row);
                occupied.mark(x, y);
            }
        }

        // Act
        let path =
            maps.find_path_into_reach(BOSS_MAP, center(80, 131), target, SHORT_REACH, &occupied);

        // Assert
        assert!(path.is_none());
    }

    #[test]
    fn source_mounted_grid_ignores_npc_and_low_obstacles_but_not_map_walls() {
        // Arrange: mounted/flying FindPath reads m_ObstMount, which does not
        // receive on-foot NPC_OBST writes or LOW_OBST cells.
        let mut values = vec![0; 6];
        values[2] = LOW_OBST;
        let grid = PassGrid::from_values(6, 1, values.clone());
        let start = center(0, 0);
        let end = center(5, 0);
        let mut occupied = SourceNpcOccupancy::default();
        occupied.mark(center(3, 0).0, center(3, 0).1);

        // Act
        let on_foot = grid
            .find_source_path_with_occupancy(start.0, start.1, end.0, end.1, false, &occupied)
            .expect("on-foot fallback");
        let mounted = grid
            .find_source_path_with_occupancy(start.0, start.1, end.0, end.1, true, &occupied)
            .expect("mounted route");
        values[4] = MAP_OBST;
        let walled = PassGrid::from_values(6, 1, values)
            .find_source_path_with_occupancy(start.0, start.1, end.0, end.1, true, &occupied)
            .expect("mounted wall fallback");

        // Assert
        assert_eq!(on_foot.effective_end, center(1, 0));
        assert_eq!(mounted.effective_end, end);
        assert_eq!(walled.effective_end, center(3, 0));
    }

    #[test]
    fn checkpoint_limits_match_the_source_axes() {
        let map = test_map(vec![0; 15]);

        assert_eq!(
            validate_move(&map, "test", 32, 16, 160, 80, 128, 64, false),
            (160, 80, true)
        );
        assert_eq!(
            validate_move(&map, "test", 32, 16, 161, 80, 128, 64, false),
            (32, 16, false)
        );
        assert_eq!(
            validate_move(&map, "test", 32, 16, 160, 81, 128, 64, false),
            (32, 16, false)
        );
    }

    #[test]
    fn diagonal_grid_corner_uses_eight_directional_semantics() {
        let mut values = vec![0; 15];
        values[1] = MAP_OBST;
        values[5] = MAP_OBST;
        let map = test_map(values);
        assert!(map.is_segment_passable("test", 32, 16, 96, 48, false));
    }

    #[test]
    fn negative_axis_movement_can_end_exactly_on_a_cell_boundary() {
        let open = test_map(vec![0; 15]);
        assert!(open.is_segment_passable("test", 120, 68, 128, 64, false));

        let mut blocked = vec![0; 15];
        blocked[13] = MAP_OBST;
        let blocked = test_map(blocked);
        assert!(!blocked.is_segment_passable("test", 120, 68, 192, 64, false));
    }

    #[test]
    fn loads_generated_source_catalogue() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let maps = PassabilityMap::load(&data);
        assert_eq!(maps.map_count(), 92);
        assert_eq!(maps.collision_at("杭州城", 0, 0), CollisionClass::Passable);
    }

    #[test]
    fn live_hangzhou_detour_uses_valid_source_checkpoints() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let maps = PassabilityMap::load(&data);
        let route = [
            (6_496, 8_432),
            (6_560, 8_432),
            (6_624, 8_464),
            (6_560, 8_496),
            (6_496, 8_528),
            (6_432, 8_560),
            (6_368, 8_560),
            (6_304, 8_528),
            (6_304, 8_496),
        ];

        for segment in route.windows(2) {
            let (start_x, start_y) = segment[0];
            let (dest_x, dest_y) = segment[1];
            assert_eq!(
                validate_move(
                    &maps,
                    "杭州城",
                    start_x,
                    start_y,
                    dest_x,
                    dest_y,
                    128,
                    64,
                    false,
                ),
                (dest_x, dest_y, true),
                "invalid live route segment ({start_x},{start_y}) -> ({dest_x},{dest_y})",
            );
        }
    }

    #[test]
    fn live_hangzhou_long_return_reaches_yan_laohan_interaction_range() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let maps = PassabilityMap::load(&data);
        let start = (6_624, 16_137);
        let yan_laohan = (7_136, 9_904);
        let path = maps
            .find_source_path(
                "杭州城",
                start.0,
                start.1,
                yan_laohan.0,
                yan_laohan.1,
                false,
            )
            .expect("long return route to Yan Laohan");
        let end = path.waypoints.last().copied().expect("route endpoint");
        assert!(
            end.0.abs_diff(yan_laohan.0) < 200 && end.1.abs_diff(yan_laohan.1) < 100,
            "route stopped outside NPC talk range: {end:?}"
        );
    }

    #[test]
    fn pathfinder_scratch_reuse_leaves_no_stale_distances_across_grid_sizes() {
        let small = PassGrid::from_values(10, 10, vec![0u16; 100]);
        let mut blocked_values = vec![0u16; 20 * 20];
        for row in 0..20 {
            blocked_values[row * 20 + 10] = MAP_OBST;
        }
        let blocked = PassGrid::from_values(20, 20, blocked_values);

        let first = small
            .find_source_path(32, 16, 256, 128, false)
            .expect("small grid route");
        // Unreachable cross-wall query on a larger grid grows and dirties the scratch buffer.
        let detoured = blocked.find_source_path(32, 16, 544, 16, false);
        assert!(detoured.is_some());
        // Subsequent query on the smaller grid must yield the exact same route and leave scratch clean.
        let second = small
            .find_source_path(32, 16, 256, 128, false)
            .expect("small grid route after larger blocked query");
        assert_eq!(first.waypoints, second.waypoints);
        PATHFINDER_SCRATCH.with(|cell| {
            let scratch = cell.borrow();
            assert!(scratch.changed.is_empty());
            assert!(scratch.distances.iter().all(|&v| v == 0));
        });
    }
}
