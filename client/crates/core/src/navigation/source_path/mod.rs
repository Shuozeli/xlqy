//! Client-side source pathfinding (`KmMapPath::FindPath`).
//!
//! The original client finds every owner route locally and only tells the
//! server where it runs; the server validates each step. A local route is
//! the same typed [`PathResponse`] an authoritative path reply carries, so
//! the walker applies it through [`super::plan_path_reply`] unchanged.

mod finder;
mod grid;

pub use finder::{find_source_path, SourcePath};
pub use grid::{
    ObstacleClass, ObstacleGridError, SourceObstacleGrid, SourceOccupancy, CELL_HEIGHT, CELL_WIDTH,
};

use crate::{MapCoord, PathResponse};

fn coord((x, y): (u16, u16)) -> MapCoord {
    MapCoord {
        x: i32::from(x),
        y: i32::from(y),
    }
}

/// The path reply the server would send for this request: a found route, or
/// the empty failure reply (request end, no waypoints) the walker treats as
/// source FindPath failure.
pub fn local_path_response(
    grid: &SourceObstacleGrid,
    start: (u16, u16),
    end: (u16, u16),
    mounted: bool,
    occupancy: &SourceOccupancy,
) -> PathResponse {
    let request_end = coord(end);
    match (start != end)
        .then(|| find_source_path(grid, start, end, mounted, occupancy))
        .flatten()
    {
        Some(path) => PathResponse {
            request_end,
            effective_end: coord(path.effective_end),
            target_was_blocked: path.target_was_blocked,
            waypoints: path.waypoints.into_iter().map(coord).collect(),
        },
        None => PathResponse {
            request_end,
            effective_end: request_end,
            ..Default::default()
        },
    }
}

#[cfg(test)]
mod tests;
