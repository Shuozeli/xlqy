//! The facade's map digest and world store as the shared walker's grid and
//! world.

use xlqy_core::navigation::source_path::{SourceObstacleGrid, SourceOccupancy};
use xlqy_core::{MapNavDigest, WorldSnapshot};
use xlqy_movement::{NavGrid, RouteWorld, RunContext};

/// The current map's navigation file (with its static obstacle grid).
pub(crate) struct DigestGrid<'a>(pub(crate) Option<&'a MapNavDigest>);

impl NavGrid for DigestGrid<'_> {
    fn loaded_for(&self) -> &str {
        self.0.map_or("", |digest| digest.map.as_str())
    }

    fn obstacles(&self) -> Option<&SourceObstacleGrid> {
        self.0.and_then(|digest| digest.obstacles.as_ref())
    }

    fn cell_size(&self) -> (f32, f32) {
        self.0.map_or((64.0, 32.0), |digest| {
            (digest.cell_width, digest.cell_height)
        })
    }

    fn is_blocked(&self, x: f32, y: f32) -> bool {
        self.0.is_some_and(|digest| digest.is_blocked((x, y)))
    }
}

/// The authoritative world as the walker reads it.
pub(crate) struct StoreWorld<'a>(pub(crate) Option<&'a WorldSnapshot>);

impl RouteWorld for StoreWorld<'_> {
    fn mounted(&self) -> bool {
        self.0.is_some_and(|world| world.char.mount)
    }

    fn occupancy(&self) -> SourceOccupancy {
        self.0
            .map(xlqy_movement::world_occupancy)
            .unwrap_or_default()
    }
}

/// A DoRun's speed and mount as the world holds them now.
pub(crate) fn run_context(world: Option<&WorldSnapshot>) -> RunContext {
    RunContext {
        speed: world.map_or(xlqy_core::SOURCE_BASE_SPEED, |world| {
            xlqy_core::clamp_source_speed(world.char.speed)
        }),
        mounted: world.is_some_and(|world| world.char.mount),
    }
}
