use super::{grid, standing, TestGrid};
use crate::{
    advance_clock, apply_move_result, request_walk_path, run_ticks, stand_in_place, walk_step,
    EmptyWorld, MoveCommand, Outbox, RunContext, StepFrame, Vec2,
};

const RUN: RunContext = RunContext {
    speed: 4,
    mounted: false,
};

#[test]
fn a_single_click_recovers_at_every_tick_around_the_lost_retry() {
    let grid = TestGrid {
        obstacles: grid(40, 80, &[]),
    };
    let destination = Vec2::new(1504.0, 112.0);
    for click_tick in 24..=60 {
        let mut walker = standing(Vec2::new(96.0, 112.0));
        let mut out = Outbox::new();
        request_walk_path(&mut walker, Vec2::new(2016.0, 112.0), RUN, &mut out);
        let mut clicked = false;
        for frame in 0..1000 {
            if !clicked && walker.hold.ticks() == click_tick {
                request_walk_path(&mut walker, destination, RUN, &mut out);
                clicked = true;
            }
            advance_clock(&mut walker, 1.0 / 60.0);
            let timing = StepFrame {
                now_ms: frame * 17,
                delta_seconds: 1.0 / 60.0,
                speed: RUN.speed,
            };
            walk_step(&mut walker, timing, &grid, &EmptyWorld, &mut out);
            // No confirmation until the player clicks again. A Run alone
            // never acknowledges a position on the server.
            for command in out.drain(..) {
                if let MoveCommand::Move { x, y } = command {
                    if clicked {
                        apply_move_result(&mut walker, (x, y), true, &mut Outbox::new());
                    }
                }
            }
        }
        assert!(clicked);
        assert_eq!(
            walker.last_server, destination,
            "click at tick {click_tick}"
        );
        assert_eq!(walker.pos, destination);
    }
}

#[test]
fn coalesced_input_uses_the_latest_destination_and_stop_cancels_it() {
    let grid = TestGrid {
        obstacles: grid(40, 80, &[]),
    };
    let mut walker = standing(Vec2::new(312.0, 112.0));
    walker.last_server = Vec2::new(96.0, 112.0);
    walker.run_active = true;
    walker.target = Some(Vec2::new(416.0, 112.0));
    let mut out = Outbox::new();
    run_ticks(&mut walker, &grid, &EmptyWorld, 4, 25, &mut out);
    out.clear();
    for x in [640.0, 704.0, 768.0] {
        request_walk_path(&mut walker, Vec2::new(x, 112.0), RUN, &mut out);
    }
    assert_eq!(
        out.iter()
            .filter(|c| matches!(c, MoveCommand::Move { .. }))
            .count(),
        1
    );
    out.clear();
    run_ticks(&mut walker, &grid, &EmptyWorld, 4, 24, &mut out);
    assert!(out.is_empty());
    let mut stopped = walker.clone();
    run_ticks(&mut walker, &grid, &EmptyWorld, 4, 1, &mut out);
    assert!(matches!(
        out.as_slice(),
        [
            MoveCommand::Run { dest_x: 768, .. },
            MoveCommand::Move { x: 312, y: 112 }
        ]
    ));
    out.clear();
    run_ticks(&mut walker, &grid, &EmptyWorld, 4, 100, &mut out);
    assert!(out.is_empty());
    stand_in_place(&mut stopped, &mut out);
    assert_eq!(stopped.hold, Default::default());
    assert!(stopped.target.is_none());
    apply_move_result(&mut walker, (96, 112), false, &mut out);
    assert_eq!(walker.hold, Default::default());
    assert_eq!(walker.pos, walker.last_server);
}
