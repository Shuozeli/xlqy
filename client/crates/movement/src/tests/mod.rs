//! Behaviour tests of the shared movement and cast rules.

mod aim_tests;
mod cast_clock_tests;
mod cast_gate_tests;
mod cast_intent_tests;
mod press_tests;
mod retry_tests;
mod route_tests;
mod stick_tests;
mod unreachable_tests;

use glam::Vec2;
use xlqy_core::navigation::source_path::{ObstacleClass, SourceObstacleGrid};

use crate::NavGrid;

pub(crate) const MAP: &str = "test-map";

/// An all-passable `cols` x `rows` grid with the listed blocked cells.
pub(crate) fn grid(cols: usize, rows: usize, blocked: &[(usize, usize)]) -> SourceObstacleGrid {
    let mut classes = vec![ObstacleClass::Passable; cols * rows];
    for &(col, row) in blocked {
        classes[row * cols + col] = ObstacleClass::MapObstacle;
    }
    SourceObstacleGrid::from_classes(cols, rows, classes).expect("grid")
}

/// A loaded map grid for the walker.
pub(crate) struct TestGrid {
    pub obstacles: SourceObstacleGrid,
}

impl NavGrid for TestGrid {
    fn loaded_for(&self) -> &str {
        MAP
    }

    fn obstacles(&self) -> Option<&SourceObstacleGrid> {
        Some(&self.obstacles)
    }

    fn cell_size(&self) -> (f32, f32) {
        (64.0, 32.0)
    }

    fn is_blocked(&self, x: f32, y: f32) -> bool {
        let col = (x / 64.0).floor() as isize;
        let row = (y / 32.0).floor() as isize;
        self.obstacles
            .cell(col, row)
            .is_some_and(|class| !class.is_passable(false))
    }
}

/// A standing hero on `MAP` at `pos`.
pub(crate) fn standing(pos: Vec2) -> crate::Walker {
    crate::Walker {
        pos,
        have_pos: true,
        last_sent: pos,
        last_server: pos,
        prev_tick_pos: pos,
        last_map: MAP.into(),
        ..Default::default()
    }
}
