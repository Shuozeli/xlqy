//! Out of an enclosure without a mount: 轻功 carries over a low fence, from one
//! open spot to the next.
//!
//! 故事老人 of 杭州城 stands behind such a fence, and 尺素仙笺 sets every new
//! character down beside him.

use std::collections::VecDeque;

use crate::jump::{JumpFlight, JUMP_MAX_DISTANCE};
use crate::navigation::NavPoint;

const CELL: NavPoint = (64.0, 32.0);
/// Some room below the longest jump: a character rarely stands on the point.
const REACH: f32 = JUMP_MAX_DISTANCE as f32 - 40.0;
/// Spots looked at before giving up.
const MAX_SPOTS: usize = 64;
/// A person behind a counter: the closest open cell this near does.
const NEAR_GOAL: i32 = 4;

/// From where a character jumps, what it aims at, and where it comes down:
/// a jump ends at seven eighths of the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hop {
    pub from: NavPoint,
    pub to: NavPoint,
    pub land: NavPoint,
}

/// A jump costs a tenth of its length; the character may stand a bit off.
const ROOM: i64 = 3;

impl Hop {
    /// The jump that comes down at `land`.
    fn landing_at(from: NavPoint, land: NavPoint) -> Option<Self> {
        let aim = |from: f32, land: f32| (from + (land - from) * 8.0 / 7.0).round();
        let to = (aim(from.0, land.0), aim(from.1, land.1));
        let whole = |(x, y): NavPoint| (x as i32, y as i32);
        let (x, y) = JumpFlight::new(whole(from), whole(to))?.landing();
        Some(Self { from, to, land: (x as f32, y as f32) })
    }

    /// The 体力 to have for it.
    pub fn stamina(&self) -> i64 {
        let (dx, dy) = (self.to.0 - self.from.0, self.to.1 - self.from.1);
        (dx.hypot(dy * 2.0) / 10.0) as i64 + ROOM
    }
}

struct Grid<'a> {
    cols: i32,
    rows: i32,
    passable: &'a dyn Fn(NavPoint, bool) -> bool,
    /// The spot every open cell belongs to, once it was found.
    spot: Vec<u32>,
}

type Cell = (i32, i32);
const NOWHERE: u32 = u32::MAX;

fn centre((col, row): Cell) -> NavPoint {
    ((col as f32 + 0.5) * CELL.0, (row as f32 + 0.5) * CELL.1)
}

/// `KmNpc::DoJump` measures a jump so: a step up counts twice.
fn reach((col, row): Cell) -> f32 {
    (col as f32 * CELL.0).hypot(row as f32 * CELL.1 * 2.0)
}

impl Grid<'_> {
    fn index(&self, (col, row): Cell) -> usize {
        (row * self.cols + col) as usize
    }

    fn open(&self, cell: Cell) -> bool {
        (0..self.cols).contains(&cell.0)
            && (0..self.rows).contains(&cell.1)
            && (self.passable)(centre(cell), false)
    }

    /// The open cell of a point, or the closest one near it.
    fn open_near(&self, point: NavPoint) -> Option<Cell> {
        let (col, row) = ((point.0 / CELL.0) as i32, (point.1 / CELL.1) as i32);
        let around = |range: i32| -range..=range;
        around(NEAR_GOAL)
            .flat_map(|dx| around(NEAR_GOAL * 2).map(move |dy| (dx, dy)))
            .filter(|(dx, dy)| self.open((col + dx, row + dy)))
            .min_by(|a, b| reach(*a).total_cmp(&reach(*b)))
            .map(|(dx, dy)| (col + dx, row + dy))
    }

    /// Everything one can walk to from `start`; returns the cells at its edge,
    /// the closest first.
    fn fill(&mut self, start: Cell, spot: u32) -> (usize, Vec<Cell>) {
        let mut edge = Vec::new();
        let mut size = 0;
        let mut open = vec![start];
        let at = self.index(start);
        self.spot[at] = spot;
        while let Some(cell) = open.pop() {
            size += 1;
            let mut inside = true;
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let next = (cell.0 + dx, cell.1 + dy);
                if !self.open(next) {
                    inside = false;
                    continue;
                }
                let at = self.index(next);
                if self.spot[at] == NOWHERE {
                    self.spot[at] = spot;
                    open.push(next);
                }
            }
            if !inside {
                edge.push(cell);
            }
        }
        edge.sort_by(|a, b| {
            let away = |cell: &Cell| reach((cell.0 - start.0, cell.1 - start.1));
            away(a).total_cmp(&away(b))
        });
        (size, edge)
    }

    /// No wall below the arc.
    fn clear(&self, from: NavPoint, to: NavPoint) -> bool {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let steps = (dx.hypot(dy * 2.0) / 8.0).ceil();
        (0..=steps as u32).all(|step| {
            let part = step as f32 / steps.max(1.0);
            (self.passable)((from.0 + dx * part, from.1 + dy * part), true)
        })
    }
}

/// The jumps from where `from` can walk to where `to` can be walked to, the
/// fewest that do; `None` when a wall is between them, or a fence too wide for
/// somebody of this much 体力 when rested.
pub fn find(
    passable: &dyn Fn(NavPoint, bool) -> bool,
    map_size: NavPoint,
    (from, to): (NavPoint, NavPoint),
    stamina: i64,
) -> Option<Vec<Hop>> {
    let (cols, rows) = ((map_size.0 / CELL.0) as i32, (map_size.1 / CELL.1) as i32);
    if cols <= 0 || rows <= 0 {
        return None;
    }
    let blank = || vec![NOWHERE; (cols * rows) as usize];
    let mut grid = Grid { cols, rows, passable, spot: blank() };
    let (from, to) = (grid.open_near(from)?, grid.open_near(to)?);
    let away = grid.fill(from, 0).0;
    let there = grid.index(to);
    if grid.spot[there] == 0 {
        return Some(Vec::new());
    }
    let home = grid.fill(to, 1).0;
    // Search from the smaller side: the enclosure, not the city around it.
    let backwards = home < away;
    grid.spot = blank();
    let reach = REACH.min((stamina - ROOM).max(0) as f32 * 10.0);
    let ends = if backwards { (to, from) } else { (from, to) };
    let mut hops = search(&mut grid, ends, reach, backwards)?;
    if backwards {
        hops.reverse();
    }
    Some(hops)
}

/// The jumps from spot to spot; `backwards` starts where they end.
fn search(
    grid: &mut Grid,
    (from, to): (Cell, Cell),
    longest: f32,
    backwards: bool,
) -> Option<Vec<Hop>> {
    let longest = longest * 7.0 / 8.0;
    let (cols, rows) = ((longest / CELL.0) as i32, (longest / (CELL.1 * 2.0)) as i32);
    let mut jumps: Vec<Cell> = (-cols..=cols)
        .flat_map(|dx| (-rows..=rows).map(move |dy| (dx, dy)))
        .filter(|jump| reach(*jump) <= longest)
        .collect();
    // The shortest jump between two spots is found first.
    jumps.sort_by(|a, b| reach(*a).total_cmp(&reach(*b)));
    let goal = grid.index(to);

    let mut came: Vec<Option<(usize, Hop)>> = vec![None];
    let mut open = VecDeque::from([(0, grid.fill(from, 0).1)]);
    while let Some((spot, edge)) = open.pop_front() {
        for jump in &jumps {
            for cell in &edge {
                let other = (cell.0 + jump.0, cell.1 + jump.1);
                if !grid.open(other) || grid.spot[grid.index(other)] != NOWHERE {
                    continue;
                }
                let (start, end) = if backwards { (other, *cell) } else { (*cell, other) };
                let Some(hop) = Hop::landing_at(centre(start), centre(end)) else {
                    continue;
                };
                // The game refuses to aim at a fence, even when one comes down
                // before it.
                if !(grid.passable)(hop.to, false)
                    || !crate::jump::can_land((hop.land.0 as i32, hop.land.1 as i32), |x, y| {
                        (x as f32) < grid.cols as f32 * CELL.0 && (y as f32) < grid.rows as f32 * CELL.1
                            && (grid.passable)((x as f32, y as f32), false)
                    })
                    || !grid.clear(hop.from, hop.to)
                {
                    continue;
                }
                let next = came.len();
                let edge = grid.fill(other, next as u32).1;
                came.push(Some((spot, hop)));
                if grid.spot[goal] == next as u32 {
                    let mut hops = Vec::new();
                    let mut at = next;
                    while let Some((before, hop)) = came[at] {
                        hops.push(hop);
                        at = before;
                    }
                    hops.reverse();
                    return Some(hops);
                }
                if came.len() > MAX_SPOTS {
                    return None;
                }
                open.push_back((next, edge));
            }
        }
    }
    None
}
