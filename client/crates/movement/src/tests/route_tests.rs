use glam::Vec2;

use super::{grid, standing, TestGrid};
use crate::{
    advance_clock, apply_move_result, request_walk_path, walk_step, EmptyWorld, MoveCommand,
    Outbox, RunContext, StepFrame, Walker,
};

const RUN: RunContext = RunContext {
    speed: 4,
    mounted: false,
};

/// One 60 Hz display frame of the walk step, accepting every checkpoint.
fn frame(walker: &mut Walker, grid: &TestGrid, now_ms: u64, out: &mut Outbox) {
    advance_clock(walker, 1.0 / 60.0);
    let mut sent = Outbox::new();
    walk_step(
        walker,
        StepFrame {
            now_ms,
            delta_seconds: 1.0 / 60.0,
            speed: RUN.speed,
        },
        grid,
        &EmptyWorld,
        &mut sent,
    );
    for command in &sent {
        if let MoveCommand::Move { x, y } = command {
            apply_move_result(walker, (*x, *y), true, &mut Outbox::new());
        }
    }
    out.extend(sent);
}

fn open_grid() -> TestGrid {
    TestGrid {
        obstacles: grid(40, 80, &[]),
    }
}

#[test]
fn a_local_route_starts_running_in_the_same_frame() {
    // Arrange
    let grid = open_grid();
    let mut walker = standing(Vec2::new(96.0, 112.0));
    let mut out = Outbox::new();
    request_walk_path(&mut walker, Vec2::new(608.0, 112.0), RUN, &mut out);

    // Act
    frame(&mut walker, &grid, 17, &mut out);

    // Assert: no server path request; the Run left at once.
    assert!(out
        .iter()
        .all(|c| !matches!(c, MoveCommand::RequestPath { .. })));
    assert!(
        matches!(out.first(), Some(MoveCommand::Run { .. })),
        "{out:?}"
    );
    assert!(walker.run_active && walker.target.is_some());
}

#[test]
fn a_retarget_while_running_sends_a_run_and_never_stands() {
    // Arrange: half a second into a run east.
    let grid = open_grid();
    let mut walker = standing(Vec2::new(96.0, 112.0));
    let mut out = Outbox::new();
    request_walk_path(&mut walker, Vec2::new(1_200.0, 112.0), RUN, &mut out);
    for step in 0..30 {
        frame(&mut walker, &grid, step * 17, &mut out);
    }
    out.clear();

    // Act: three retargets, each 300 ms apart, then keep walking.
    for (index, destination) in [(1_200.0, 600.0), (1_200.0, 1_200.0), (300.0, 1_200.0)]
        .into_iter()
        .enumerate()
    {
        request_walk_path(
            &mut walker,
            Vec2::new(destination.0, destination.1),
            RUN,
            &mut out,
        );
        for step in 0..18 {
            frame(
                &mut walker,
                &grid,
                600 + index as u64 * 300 + step * 17,
                &mut out,
            );
        }
    }

    // Assert
    let runs = out
        .iter()
        .filter(|c| matches!(c, MoveCommand::Run { .. }))
        .count();
    let stands = out
        .iter()
        .filter(|c| matches!(c, MoveCommand::Stand { .. }))
        .count();
    assert_eq!((runs, stands), (3, 0), "{out:?}");
    assert!(walker.run_active && walker.moving);
}

#[test]
fn the_run_holds_at_the_confirmation_leash_without_checkpoint_acks() {
    // Arrange
    let grid = open_grid();
    let mut walker = standing(Vec2::new(96.0, 112.0));
    let mut out = Outbox::new();
    request_walk_path(&mut walker, Vec2::new(2_000.0, 112.0), RUN, &mut out);

    // Act: 3 s of frames, never confirming a checkpoint.
    for step in 0..180 {
        advance_clock(&mut walker, 1.0 / 60.0);
        let frame = StepFrame {
            now_ms: step * 17,
            delta_seconds: 1.0 / 60.0,
            speed: 4,
        };
        walk_step(&mut walker, frame, &grid, &EmptyWorld, &mut out);
    }

    // Assert
    assert!(walker.pos.distance(Vec2::new(96.0, 112.0)) <= 220.0 + 1.0);
    assert!(!walker.moving);
}

#[test]
fn a_rejected_checkpoint_snaps_back_and_stands_once() {
    // Arrange
    let grid = open_grid();
    let mut walker = standing(Vec2::new(96.0, 112.0));
    let mut out = Outbox::new();
    request_walk_path(&mut walker, Vec2::new(1_000.0, 112.0), RUN, &mut out);
    for step in 0..20 {
        frame(&mut walker, &grid, step * 17, &mut out);
    }
    out.clear();

    // Act
    apply_move_result(&mut walker, (160, 112), false, &mut out);

    // Assert
    assert_eq!(walker.pos, Vec2::new(160.0, 112.0));
    assert!(matches!(
        out.as_slice(),
        [MoveCommand::Stand { x: 160, y: 112, .. }]
    ));
    assert!(!walker.run_active && walker.target.is_none());
}

#[test]
fn without_a_grid_the_route_goes_to_the_server() {
    // Arrange
    let mut walker = standing(Vec2::new(96.0, 112.0));
    let mut out = Outbox::new();
    request_walk_path(&mut walker, Vec2::new(608.0, 112.0), RUN, &mut out);

    // Act
    advance_clock(&mut walker, 1.0 / 60.0);
    let frame = StepFrame {
        now_ms: 17,
        delta_seconds: 1.0 / 60.0,
        speed: 4,
    };
    walk_step(&mut walker, frame, &crate::NoGrid, &EmptyWorld, &mut out);

    // Assert
    assert!(
        matches!(out.as_slice(), [MoveCommand::RequestPath { .. }]),
        "{out:?}"
    );
    assert!(walker.path_waiting);
}
