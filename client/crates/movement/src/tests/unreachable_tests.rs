//! A route with no way at all (source FindPath failure) leaves the walker
//! standing, as in the source, but is flagged for the host to report: a
//! refused move is never silent. Only walls can cause it: nobody occupies a
//! cell, so a standing NPC never closes an exit.

use glam::Vec2;

use super::{grid, standing, TestGrid};
use crate::{
    advance_clock, request_walk_path, take_route_unreachable, walk_step, EmptyWorld, MoveCommand,
    Outbox, RunContext, StepFrame, Walker, UNREACHABLE_NOTICE_MS,
};

const RUN: RunContext = RunContext {
    speed: 4,
    mounted: false,
};

/// Cell (5, 5) = world (352, 176), its eight neighbours walled off.
fn sealed_cell(open_east: bool) -> TestGrid {
    let mut walls = Vec::new();
    for col in 4..=6 {
        for row in 4..=6 {
            if (col, row) != (5, 5) && !(open_east && (col, row) == (6, 5)) {
                walls.push((col, row));
            }
        }
    }
    TestGrid {
        obstacles: grid(40, 40, &walls),
    }
}

fn walk_once(walker: &mut Walker, grid: &TestGrid, to: Vec2) -> Outbox {
    let mut out = Outbox::new();
    request_walk_path(walker, to, RUN, &mut out);
    advance_clock(walker, 1.0 / 60.0);
    walk_step(
        walker,
        StepFrame {
            now_ms: 17,
            delta_seconds: 1.0 / 60.0,
            speed: RUN.speed,
        },
        grid,
        &EmptyWorld,
        &mut out,
    );
    out
}

#[test]
fn a_walled_in_walker_flags_its_route_unreachable() {
    // Arrange
    let grid = sealed_cell(false);
    let mut walker = standing(Vec2::new(352.0, 176.0));

    // Act
    let out = walk_once(&mut walker, &grid, Vec2::new(1_600.0, 176.0));

    // Assert
    assert!(
        !out.iter().any(|c| matches!(c, MoveCommand::Run { .. })),
        "{out:?}"
    );
    assert!(take_route_unreachable(&mut walker, 1_000));
    assert!(!walker.route_unreachable);
}

#[test]
fn the_same_pocket_with_the_exit_free_still_walks() {
    // Arrange
    let grid = sealed_cell(true);
    let mut walker = standing(Vec2::new(352.0, 176.0));

    // Act
    let out = walk_once(&mut walker, &grid, Vec2::new(1_600.0, 176.0));

    // Assert
    assert!(
        out.iter().any(|c| matches!(c, MoveCommand::Run { .. })),
        "{out:?}"
    );
    assert!(!take_route_unreachable(&mut walker, 1_000));
}

#[test]
fn a_route_inside_the_own_cell_is_not_unreachable() {
    // Arrange
    let grid = sealed_cell(false);
    let mut walker = standing(Vec2::new(352.0, 176.0));

    // Act
    walk_once(&mut walker, &grid, Vec2::new(360.0, 180.0));

    // Assert
    assert!(!take_route_unreachable(&mut walker, 1_000));
}

#[test]
fn repeated_unreachable_routes_are_reported_once_per_interval() {
    // Arrange
    let mut walker = Walker::default();

    // Act
    let reported: Vec<bool> = [0, 500, UNREACHABLE_NOTICE_MS]
        .into_iter()
        .map(|now| {
            walker.route_unreachable = true;
            take_route_unreachable(&mut walker, now)
        })
        .collect();

    // Assert
    assert_eq!(reported, [true, false, true]);
}

#[test]
fn a_push_into_the_adjacent_wall_is_not_unreachable() {
    // Arrange
    let grid = sealed_cell(false);
    let mut walker = standing(Vec2::new(352.0, 176.0));

    // Act: toward the wall cell right next to the walker.
    walk_once(&mut walker, &grid, Vec2::new(416.0, 176.0));

    // Assert
    assert!(!take_route_unreachable(&mut walker, 1_000));
}
