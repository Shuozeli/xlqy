//! Port of the selected client's `KmMapPath::FindPath` (the same algorithm
//! the server's `passability::SourcePathfinder` runs).
//!
//! The source client finds paths locally; the server validates every Run.
//! This keeps the alternating A/B neighbour order, the backtrace ties, both
//! fixed search limits, and the endpoint fallback for blocked or
//! disconnected targets, so a client route equals the server's route over
//! the same grid and occupancy.

use super::grid::{ObstacleClass, SourceObstacleGrid, SourceOccupancy, CELL_HEIGHT, CELL_WIDTH};

const NPC_OBST: i32 = 65_533;
const LOW_OBST: i32 = 65_534;
const MAP_OBST: i32 = 65_535;
const MAX_LENGTH: usize = 1_000;
const MAX_CHANGE: usize = 1_000_000;

type Step = (isize, isize);
const EXPAND_A: [Step; 8] = [
    (0, -1),
    (0, 1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (-1, -1),
    (1, 1),
    (1, -1),
];
const EXPAND_B: [Step; 8] = [
    (0, -1),
    (0, 1),
    (-1, 0),
    (1, 0),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];
const BACKTRACE: [Step; 8] = [
    (0, -1),
    (0, 1),
    (-1, 0),
    (1, 0),
    (-1, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
];

/// One source path: cell-centre waypoints excluding the start cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourcePath {
    pub waypoints: Vec<(u16, u16)>,
    pub effective_end: (u16, u16),
    pub target_was_blocked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cell {
    col: isize,
    row: isize,
}

impl Cell {
    fn offset(self, (dx, dy): Step) -> Self {
        Self {
            col: self.col + dx,
            row: self.row + dy,
        }
    }

    fn centre(self) -> Option<(u16, u16)> {
        let col = u32::try_from(self.col).ok()?;
        let row = u32::try_from(self.row).ok()?;
        let x = col * u32::from(CELL_WIDTH) + u32::from(CELL_WIDTH / 2);
        let y = row * u32::from(CELL_HEIGHT) + u32::from(CELL_HEIGHT / 2);
        Some((u16::try_from(x).ok()?, u16::try_from(y).ok()?))
    }
}

struct Finder<'a> {
    grid: &'a SourceObstacleGrid,
    mounted: bool,
    occupancy: &'a SourceOccupancy,
    cleared_end: Option<Cell>,
    distances: Vec<u16>,
    changed: Vec<usize>,
}

/// Source `KmMapPath::FindPath` from (`start`) to (`end`) world points.
/// `None` is a source FindPath failure: the caller stands.
pub fn find_source_path(
    grid: &SourceObstacleGrid,
    start: (u16, u16),
    end: (u16, u16),
    mounted: bool,
    occupancy: &SourceOccupancy,
) -> Option<SourcePath> {
    let mut finder = Finder {
        grid,
        mounted,
        occupancy,
        cleared_end: None,
        distances: vec![0; grid.cols() * grid.rows()],
        changed: Vec::new(),
    };
    finder.find(start, end)
}

impl Finder<'_> {
    fn index(&self, cell: Cell) -> Option<usize> {
        let col = usize::try_from(cell.col).ok()?;
        let row = usize::try_from(cell.row).ok()?;
        (col < self.grid.cols() && row < self.grid.rows()).then_some(row * self.grid.cols() + col)
    }

    fn obstacle(&self, cell: Cell) -> i32 {
        match self.grid.cell(cell.col, cell.row) {
            None => -1,
            Some(ObstacleClass::Passable)
                if !self.mounted
                    && self.cleared_end != Some(cell)
                    && self.occupancy.contains_cell(cell.col, cell.row) =>
            {
                NPC_OBST
            }
            Some(ObstacleClass::Passable) => 0,
            Some(ObstacleClass::LowObstacle) if self.mounted => 0,
            Some(ObstacleClass::LowObstacle) => LOW_OBST,
            Some(ObstacleClass::MapObstacle) => MAP_OBST,
        }
    }

    fn distance(&self, cell: Cell) -> i32 {
        let Some(index) = self.index(cell) else {
            return -1;
        };
        match self.distances[index] {
            0 => self.obstacle(cell),
            distance => i32::from(distance),
        }
    }

    fn set_distance(&mut self, cell: Cell, value: u16) {
        if let Some(index) = self.index(cell) {
            if self.changed.len() < MAX_CHANGE {
                self.distances[index] = value;
                self.changed.push(index);
            }
        }
    }

    fn clear_distance(&mut self, cell: Cell) {
        if let Some(index) = self.index(cell) {
            self.distances[index] = 0;
        }
    }

    fn restore(&mut self) {
        while let Some(index) = self.changed.pop() {
            self.distances[index] = 0;
        }
    }

    fn expand(
        &mut self,
        point: Cell,
        next: &mut Vec<Cell>,
        order: &[Step; 8],
        distance: u16,
        end: Cell,
    ) -> bool {
        for step in order {
            let candidate = point.offset(*step);
            if self.distance(candidate) != 0 {
                continue;
            }
            self.set_distance(candidate, distance.saturating_add(1));
            if next.len() < MAX_LENGTH {
                next.push(candidate);
            }
            if candidate == end {
                return true;
            }
            if next.len() >= MAX_LENGTH {
                return false;
            }
        }
        false
    }

    fn exhausted(&self, frontier: &[Cell]) -> bool {
        self.changed.len() >= MAX_CHANGE || frontier.len() >= MAX_LENGTH || frontier.is_empty()
    }

    fn fill(&mut self, start: Cell, end: Cell) -> Option<u16> {
        let (mut a, mut b) = (vec![start], Vec::new());
        let mut distance = 1_u16;
        self.set_distance(start, 1);
        loop {
            if self.exhausted(&a) {
                return None;
            }
            b.clear();
            let frontier = std::mem::take(&mut a);
            for point in &frontier {
                if self.expand(*point, &mut b, &EXPAND_A, distance, end) {
                    return Some(distance);
                }
            }
            a = frontier;
            distance = distance.saturating_add(1);
            if self.exhausted(&b) {
                return None;
            }
            a.clear();
            let frontier = std::mem::take(&mut b);
            for point in &frontier {
                if self.expand(*point, &mut a, &EXPAND_B, distance, end) {
                    return Some(distance);
                }
            }
            b = frontier;
            distance = distance.saturating_add(1);
        }
    }

    fn plot(&self, start: Cell, end: Cell, count: u16) -> Option<Vec<Cell>> {
        let mut reverse = vec![end];
        let mut current = end;
        for _ in 0..=count {
            let mut best = LOW_OBST - 1;
            let mut predecessor = None;
            for step in BACKTRACE {
                let candidate = current.offset(step);
                let value = self.distance(candidate);
                if value > 0 && value < best {
                    best = value;
                    predecessor = Some(candidate);
                }
            }
            current = predecessor?;
            reverse.push(current);
            if current == start {
                reverse.reverse();
                // Exclude the confirmed start cell, then cap at the source
                // reply length (the reachable first segment).
                reverse.remove(0);
                reverse.truncate(MAX_LENGTH);
                return Some(reverse);
            }
        }
        None
    }

    fn step_toward(start: Cell, end: Cell) -> Cell {
        Cell {
            col: end.col + (start.col - end.col).signum(),
            row: end.row + (start.row - end.row).signum(),
        }
    }

    fn nearest_end(&self, start: Cell, mut end: Cell) -> Cell {
        loop {
            end = Self::step_toward(start, end);
            if self.distance(end) == 0 || end == start {
                return end;
            }
        }
    }

    fn distance_map_end(&self, start: Cell, mut end: Cell) -> Cell {
        loop {
            end = Self::step_toward(start, end);
            let value = self.distance(end);
            if (value > 0 && value < LOW_OBST - 1) || end == start {
                return end;
            }
        }
    }

    fn find(&mut self, start: (u16, u16), end: (u16, u16)) -> Option<SourcePath> {
        let cell_of = |(x, y): (u16, u16)| Cell {
            col: (x / CELL_WIDTH) as isize,
            row: (y / CELL_HEIGHT) as isize,
        };
        let (start, requested) = (cell_of(start), cell_of(end));
        self.index(start)?;
        self.index(requested)?;
        let end_obstacle = self.obstacle(requested);
        let mut end = if end_obstacle >= LOW_OBST {
            self.nearest_end(start, requested)
        } else {
            // FindPath temporarily opens a low/NPC-occupied target cell but
            // rejects an occupied one-step route below.
            self.cleared_end = Some(requested);
            requested
        };
        loop {
            self.restore();
            if start == end {
                return None;
            }
            if let Some(distance) = self.fill(start, end) {
                let cells = self.plot(start, end, distance)?;
                self.restore();
                if (end_obstacle != 0 && cells.len() == 1) || cells.is_empty() {
                    return None;
                }
                let waypoints = cells
                    .into_iter()
                    .map(Cell::centre)
                    .collect::<Option<Vec<_>>>()?;
                return Some(SourcePath {
                    effective_end: *waypoints.last()?,
                    waypoints,
                    target_was_blocked: end_obstacle != 0,
                });
            }
            self.clear_distance(start);
            if end_obstacle < LOW_OBST {
                self.clear_distance(end);
            }
            end = self.distance_map_end(start, end);
            self.restore();
            self.cleared_end = None;
        }
    }
}
