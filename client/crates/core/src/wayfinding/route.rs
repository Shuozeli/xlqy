//! The whole way across one map.
//!
//! The game's own path finder gives up behind a few buildings (its search is
//! capped), so a walk across a city stops at the first wall. This one looks at
//! the whole map and hands out points close enough for the game's finder.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::navigation::{distance, NavPoint};

const CELL: NavPoint = (64.0, 32.0);
/// Cells between two points of the route.
const STRIDE: usize = 12;
/// A goal inside a wall or a stall: the closest reachable cell this near does.
const NEAR_GOAL: f32 = 320.0;
const UNSEEN: u32 = u32::MAX;

/// Points from `from` to `to`, ending at `to` itself, or as close as one can
/// walk; `None` when no way leads there.
pub fn find(
    passable: &dyn Fn(NavPoint) -> bool,
    map_size: NavPoint,
    from: NavPoint,
    to: NavPoint,
) -> Option<Vec<NavPoint>> {
    let cols = (map_size.0 / CELL.0) as i32;
    let rows = (map_size.1 / CELL.1) as i32;
    if cols <= 0 || rows <= 0 {
        return None;
    }
    let cell = |point: NavPoint| {
        (
            ((point.0 / CELL.0) as i32).clamp(0, cols - 1),
            ((point.1 / CELL.1) as i32).clamp(0, rows - 1),
        )
    };
    let index = |(col, row): (i32, i32)| (row * cols + col) as usize;
    let centre = |index: usize| {
        let (col, row) = (index as i32 % cols, index as i32 / cols);
        ((col as f32 + 0.5) * CELL.0, (row as f32 + 0.5) * CELL.1)
    };
    let free = |(col, row): (i32, i32)| {
        col >= 0 && row >= 0 && col < cols && row < rows && passable(centre(index((col, row))))
    };
    let (start, goal) = (index(cell(from)), index(cell(to)));
    let left = |at: usize| distance(centre(at), centre(goal)) as u32;

    let mut cost = vec![UNSEEN; (cols * rows) as usize];
    let mut came_from = vec![UNSEEN; cost.len()];
    let mut open = BinaryHeap::from([Reverse((left(start), start))]);
    cost[start] = 0;
    let mut closest = (left(start), start);
    while let Some(Reverse((total, at))) = open.pop() {
        if at == goal {
            closest = (0, at);
            break;
        }
        if total > cost[at].saturating_add(left(at)) {
            continue;
        }
        closest = closest.min((left(at), at));
        let (col, row) = (at as i32 % cols, at as i32 / cols);
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let next = (col + dx, row + dy);
            // No cutting across the corner of a wall.
            if !free(next) || (dx != 0 && dy != 0 && !(free((next.0, row)) && free((col, next.1)))) {
                continue;
            }
            let to_next = cost[at] + (dx as f32 * CELL.0).hypot(dy as f32 * CELL.1) as u32;
            let next = index(next);
            if to_next < cost[next] {
                cost[next] = to_next;
                came_from[next] = at as u32;
                open.push(Reverse((to_next + left(next), next)));
            }
        }
    }
    if closest.0 as f32 > NEAR_GOAL {
        return None;
    }
    let mut cells = vec![closest.1];
    while came_from[cells[cells.len() - 1]] != UNSEEN {
        cells.push(came_from[cells[cells.len() - 1]] as usize);
    }
    cells.reverse();
    // The game's own finder does not look for the closest cell this far.
    let to = if closest.1 == goal { to } else { centre(closest.1) };
    let mut points: Vec<NavPoint> =
        cells.iter().skip(STRIDE).step_by(STRIDE).map(|at| centre(*at)).collect();
    // The last stride ends at the goal itself.
    if cells.len() % STRIDE != 0 && points.last().is_some_and(|last| distance(*last, to) < 200.0) {
        points.pop();
    }
    points.push(to);
    Some(points)
}
