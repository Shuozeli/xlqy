//! What the walker sends, and what it reads from the client's world.

use glam::Vec2;
use xlqy_core::navigation::source_path::{SourceObstacleGrid, SourceOccupancy};

/// One movement packet or local action the client must issue, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum MoveCommand {
    /// `NM_SPC_RUN` (`C2sRun`).
    Run {
        x: u16,
        y: u16,
        dest_x: u16,
        dest_y: u16,
        speed: u8,
    },
    /// A reported position (`NM_SPC_POS` checkpoint, `C2sMove`).
    Move { x: u16, y: u16 },
    /// `NM_SPC_STAND` (`C2sStand`).
    Stand { x: u16, y: u16, direction: u8 },
    /// Ask the server for a path: the current map has no static grid here.
    RequestPath {
        map: String,
        start: Vec2,
        end: Vec2,
        mounted: bool,
    },
    /// The pending entity action, now inside its source rectangle (or
    /// unrouted): `attack`/`talk`/`pickup` with its target id.
    Act {
        action: String,
        argument: String,
        index: u64,
    },
}

/// Ordered outgoing commands of one walker call.
pub type Outbox = Vec<MoveCommand>;

/// The current map's passability, as each client holds it.
pub trait NavGrid {
    /// Base map name of the loaded grid (empty while none is loaded).
    fn loaded_for(&self) -> &str;
    /// The static source obstacle grid (client-side FindPath), if known.
    fn obstacles(&self) -> Option<&SourceObstacleGrid>;
    /// Obstacle window cell size (world units).
    fn cell_size(&self) -> (f32, f32);
    /// Whether the world point lies in a blocked cell of the window.
    fn is_blocked(&self, x: f32, y: f32) -> bool;
}

/// What the route reads from the authoritative world at call time.
pub trait RouteWorld {
    /// The character rides a mount (mounted FindPath, no actor occupancy).
    fn mounted(&self) -> bool;
    /// Source `NPC_OBST` occupancy of the visible standing actors.
    fn occupancy(&self) -> SourceOccupancy;
}

/// A world without a mount or visible actors (tests, before login).
#[derive(Clone, Copy, Debug, Default)]
pub struct EmptyWorld;

impl RouteWorld for EmptyWorld {
    fn mounted(&self) -> bool {
        false
    }

    fn occupancy(&self) -> SourceOccupancy {
        SourceOccupancy::default()
    }
}

/// No grid loaded: every route goes to the server.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoGrid;

impl NavGrid for NoGrid {
    fn loaded_for(&self) -> &str {
        ""
    }

    fn obstacles(&self) -> Option<&SourceObstacleGrid> {
        None
    }

    fn cell_size(&self) -> (f32, f32) {
        (0.0, 0.0)
    }

    fn is_blocked(&self, _x: f32, _y: f32) -> bool {
        false
    }
}

/// Source `KmNpc::SetObst(NPC_OBST)`: standing actors visible on this map
/// occupy their cell for an on-foot route (the server applies the same rule
/// to its own copy of the actors).
pub fn world_occupancy(world: &xlqy_core::WorldSnapshot) -> SourceOccupancy {
    let mut occupancy = SourceOccupancy::default();
    for entity in &world.entities {
        let standing = match entity.kind.as_str() {
            "npc" | "enemy" | "pet" | "summon" => entity.state == 1,
            "player" => matches!(entity.state, 1 | 4),
            _ => false,
        };
        if let (true, Ok(x), Ok(y)) = (standing, u16::try_from(entity.x), u16::try_from(entity.y)) {
            occupancy.mark(x, y);
        }
    }
    occupancy
}

/// The source coordinate pair the server would record for `point`.
pub fn source_point(point: Vec2) -> (u16, u16) {
    (
        xlqy_core::source_coordinate(point.x),
        xlqy_core::source_coordinate(point.y),
    )
}
