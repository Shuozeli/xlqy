use super::*;
use crate::{MapCoord, PathResponse};

const MAP: &str = "杭州城";

fn placed() -> Navigator {
    let mut navigator = Navigator::default();
    navigator.observe_placement(MAP, (1_000.0, 1_000.0));
    navigator
}

fn path(end: (i32, i32), waypoints: &[(i32, i32)]) -> PathResponse {
    PathResponse {
        request_end: MapCoord { x: end.0, y: end.1 },
        effective_end: MapCoord { x: end.0, y: end.1 },
        target_was_blocked: false,
        waypoints: waypoints.iter().map(|&(x, y)| MapCoord { x, y }).collect(),
    }
}

fn walking_to(end: (i32, i32), waypoints: &[(i32, i32)]) -> Navigator {
    let mut navigator = placed();
    navigator.travel("药店", (end.0 as f32, end.1 as f32), None);
    navigator.on_path_reply(1, &path(end, waypoints), (64.0, 32.0), |_| false);
    navigator
}

fn talk(target: (f32, f32)) -> PendingAction {
    PendingAction {
        action: "talk".into(),
        target_id: "npc-1".into(),
        target,
    }
}

#[test]
fn travel_requests_the_authoritative_path_for_the_current_map() {
    // Arrange
    let mut navigator = placed();

    // Act
    let commands = navigator.travel("药店老板", (2_000.0, 1_500.0), None);

    // Assert
    assert_eq!(
        commands,
        vec![NavCommand::RequestPath {
            request_id: 1,
            map: MAP.into(),
            start: (1_000, 1_000),
            end: (2_000, 1_500),
        }]
    );
    assert_eq!(navigator.phase(), NavPhase::Planning);
    assert_eq!(navigator.label(), "药店老板");
}

#[test]
fn travel_before_placement_fails_closed() {
    // Arrange
    let mut navigator = Navigator::default();

    // Act
    let commands = navigator.travel("药店", (2_000.0, 1_500.0), None);

    // Assert
    assert!(commands.is_empty());
    assert_eq!(navigator.phase(), NavPhase::Failed(NavFailure::NotPlaced));
}

#[test]
fn first_tick_sends_run_to_the_requested_destination() {
    // Arrange
    let mut navigator = walking_to((1_064, 1_032), &[(1_064, 1_032)]);

    // Act
    let commands = navigator.tick(0.040, 4);

    // Assert
    assert_eq!(
        commands[0],
        NavCommand::Run {
            x: 1_000,
            y: 1_000,
            dest_x: 1_064,
            dest_y: 1_032,
            speed: 4,
        }
    );
    assert_eq!(navigator.position(), (1_008.0, 1_004.0));
    assert_eq!(navigator.phase(), NavPhase::Walking);
}

#[test]
fn reaching_the_last_waypoint_reports_it_and_stands() {
    // Arrange
    let mut navigator = walking_to((1_016, 1_008), &[(1_016, 1_008)]);
    navigator.tick(0.040, 4);

    // Act
    let commands = navigator.tick(0.040, 4);

    // Assert
    assert_eq!(
        commands,
        vec![
            NavCommand::Move { x: 1_016, y: 1_008 },
            NavCommand::Stand {
                x: 1_016,
                y: 1_008,
                direction: crate::source_direction_from_vector(16.0, 8.0),
            },
        ]
    );
    assert_eq!(navigator.phase(), NavPhase::Arrived);
}

#[test]
fn a_pending_talk_is_sent_once_inside_the_talk_rectangle() {
    // Arrange
    let mut navigator = placed();
    let npc = (1_400.0, 1_000.0);
    navigator.travel("药店老板", npc, Some(talk(npc)));
    navigator.on_path_reply(
        1,
        &path((1_400, 1_000), &[(1_400, 1_000)]),
        (64.0, 32.0),
        |_| false,
    );

    // Act
    let mut commands = Vec::new();
    for _ in 0..40 {
        commands.extend(navigator.tick(0.040, 4));
    }

    // Assert
    let interact = NavCommand::Interact {
        action: "talk".into(),
        target_id: "npc-1".into(),
    };
    assert_eq!(
        commands
            .iter()
            .filter(|command| **command == interact)
            .count(),
        1
    );
    assert!(matches!(
        commands[commands.len() - 2],
        NavCommand::Stand { .. }
    ));
    assert_eq!(commands.last(), Some(&interact));
    assert_eq!(navigator.phase(), NavPhase::Arrived);
}

#[test]
fn talk_in_range_needs_no_path() {
    // Arrange
    let mut navigator = placed();
    let npc = (1_100.0, 1_050.0);

    // Act
    let commands = navigator.travel("药店老板", npc, Some(talk(npc)));

    // Assert
    assert_eq!(
        commands,
        vec![NavCommand::Interact {
            action: "talk".into(),
            target_id: "npc-1".into(),
        }]
    );
    assert_eq!(navigator.phase(), NavPhase::Arrived);
}

#[test]
fn a_stale_reply_is_ignored() {
    // Arrange
    let mut navigator = placed();
    navigator.travel("甲", (2_000.0, 2_000.0), None);
    navigator.travel("乙", (3_000.0, 3_000.0), None);

    // Act
    let commands = navigator.on_path_reply(
        1,
        &path((2_000, 2_000), &[(2_000, 2_000)]),
        (64.0, 32.0),
        |_| false,
    );

    // Assert
    assert!(commands.is_empty());
    assert_eq!(navigator.phase(), NavPhase::Planning);
}

#[test]
fn a_path_error_fails_with_no_path() {
    // Arrange
    let mut navigator = placed();
    navigator.travel("甲", (2_000.0, 2_000.0), None);

    // Act
    navigator.on_path_error(1);

    // Assert
    assert_eq!(navigator.phase(), NavPhase::Failed(NavFailure::NoPath));
}

#[test]
fn a_rejected_checkpoint_stands_at_the_server_position() {
    // Arrange
    let mut navigator = walking_to((2_000, 1_000), &[(2_000, 1_000)]);
    navigator.tick(0.040, 4);

    // Act
    let commands = navigator.on_move_result(1_000, 1_000, false);

    // Assert
    assert!(matches!(
        commands[..],
        [NavCommand::Stand {
            x: 1_000,
            y: 1_000,
            ..
        }]
    ));
    assert_eq!(navigator.position(), (1_000.0, 1_000.0));
    assert_eq!(navigator.phase(), NavPhase::Failed(NavFailure::Rejected));
}

#[test]
fn a_portal_transition_after_the_trap_rejection_reports_the_new_map() {
    // Arrange
    let mut navigator = walking_to((2_000, 1_000), &[(2_000, 1_000)]);
    navigator.tick(0.040, 4);
    navigator.on_move_result(1_008, 1_000, false);

    // Act
    navigator.observe_placement("苏州", (500.0, 600.0));

    // Assert
    assert_eq!(navigator.phase(), NavPhase::ChangedMap);
    assert_eq!(navigator.map(), "苏州");
    assert_eq!(navigator.position(), (500.0, 600.0));
}

#[test]
fn stop_stands_and_forgets_the_destination() {
    // Arrange
    let mut navigator = walking_to((2_000, 1_000), &[(2_000, 1_000)]);
    navigator.tick(0.040, 4);

    // Act
    let commands = navigator.stop();
    let later = navigator.tick(0.040, 4);

    // Assert: the stop between waypoints is reported before the Stand.
    assert!(matches!(
        commands[..],
        [
            NavCommand::Move { x: 1_008, y: 1_000 },
            NavCommand::Stand {
                x: 1_008,
                y: 1_000,
                ..
            }
        ]
    ));
    assert!(later.is_empty());
    assert_eq!(navigator.phase(), NavPhase::Stopped);
}

#[test]
fn a_stand_between_waypoints_is_confirmed_by_the_server() {
    // Arrange: five ticks into a cell (predicted ahead of the Run start the
    // server holds), then a Stand, as in the 0.8.9 prologue chapter 4 stall.
    let mut navigator = walking_to((2_000, 1_000), &[(2_000, 1_000)]);
    for _ in 0..5 {
        navigator.tick(0.040, 4);
    }
    let commands = navigator.stop();
    let Some(NavCommand::Move { x, y }) = commands.first().cloned() else {
        panic!("stand sent no stop checkpoint: {commands:?}");
    };

    // Act
    navigator.on_move_result(x, y, true);

    // Assert: predicted and confirmed agree while standing.
    assert_eq!(navigator.position(), (f32::from(x), f32::from(y)));
    assert_eq!(navigator.last_server, navigator.position());
    assert_eq!(navigator.position(), (1_040.0, 1_000.0));
}

#[test]
fn a_rejected_stop_point_snaps_the_standing_prediction_back() {
    // Arrange
    let mut navigator = walking_to((2_000, 1_000), &[(2_000, 1_000)]);
    for _ in 0..5 {
        navigator.tick(0.040, 4);
    }
    navigator.stop();

    // Act
    let commands = navigator.on_move_result(1_000, 1_000, false);

    // Assert: no second Stand or checkpoint, prediction back on the server.
    assert!(commands.is_empty(), "{commands:?}");
    assert_eq!(navigator.position(), (1_000.0, 1_000.0));
    assert_eq!(navigator.last_server, navigator.position());
}

#[test]
fn movement_lock_refuses_travel() {
    // Arrange
    let mut navigator = placed();
    navigator.observe_control(
        crate::ControlTimers {
            fixup_seconds: 5,
            ..Default::default()
        },
        0.0,
    );

    // Act
    let commands = navigator.travel("甲", (2_000.0, 2_000.0), None);

    // Assert
    assert!(commands.is_empty());
    assert_eq!(navigator.phase(), NavPhase::Failed(NavFailure::Controlled));
}

#[test]
fn idle_navigator_adopts_the_server_position_on_the_same_map() {
    // Arrange
    let mut navigator = placed();

    // Act
    navigator.observe_placement(MAP, (1_500.0, 1_200.0));

    // Assert
    assert_eq!(navigator.position(), (1_500.0, 1_200.0));
    assert_eq!(navigator.phase(), NavPhase::Idle);
}

#[test]
fn an_npc_click_that_supersedes_a_run_reports_the_stop_point_first() {
    // Arrange: running between two waypoints of a ground route.
    let mut navigator = walking_to((1_400, 1_000), &[(1_400, 1_000)]);
    let mut started = Vec::new();
    for _ in 0..3 {
        started.extend(navigator.tick(0.040, 4));
    }
    assert!(matches!(started.first(), Some(NavCommand::Run { .. })));
    let npc = (1_900.0, 1_000.0);

    // Act
    let commands = navigator.travel("欧冶子", npc, Some(talk(npc)));

    // Assert: Pos, then Stand, then the path request from that same point.
    let Some(NavCommand::Move { x, y }) = commands.first() else {
        panic!("no stop checkpoint: {commands:?}");
    };
    assert!(*x > 1_000 && *x < 1_400 && *y == 1_000, "{x},{y}");
    assert!(matches!(commands.get(1), Some(NavCommand::Stand { .. })));
    assert!(matches!(
        commands.get(2),
        Some(NavCommand::RequestPath { start, .. }) if *start == (*x, *y)
    ));
}

#[test]
fn an_unrouted_attack_outside_the_strict_box_is_sent_from_here() {
    // Arrange: a monster at dx 63, dy 40 whose one-step route is refused.
    let mut navigator = placed();
    let monster = (1_063.0, 1_040.0);
    let attack = PendingAction {
        action: "attack".into(),
        target_id: "entity/npc/ant".into(),
        target: monster,
    };
    navigator.travel("黑蚂蚁", monster, Some(attack));

    // Act
    let commands = navigator.on_path_reply(1, &path((1_063, 1_040), &[]), (64.0, 32.0), |_| false);

    // Assert: source DoRun -> DoWithObject -> AttackObject.
    assert_eq!(
        commands,
        vec![NavCommand::Interact {
            action: "attack".into(),
            target_id: "entity/npc/ant".into(),
        }]
    );
    assert_eq!(navigator.phase(), NavPhase::Arrived);
}

#[test]
fn a_long_straight_run_reports_its_position_within_the_server_step() {
    // Arrange: one 1200 px straight segment, no corner in between.
    let mut navigator = walking_to((2_200, 1_000), &[(2_200, 1_000)]);
    let speed = 4;

    // Act: run 4 s in 50 ms frames.
    let mut sent = Vec::new();
    for _ in 0..80 {
        for command in navigator.tick(0.05, speed) {
            if let NavCommand::Move { x, y } = command {
                sent.push((x, y));
                navigator.on_move_result(x, y, true);
            }
        }
    }

    // Assert: several checkpoints, each within 128x64 of the previous one.
    assert!(sent.len() >= 4, "{sent:?}");
    let mut last = (1_000u16, 1_000u16);
    for &(x, y) in &sent {
        assert!(
            x.abs_diff(last.0) <= 128 && y.abs_diff(last.1) <= 64,
            "{last:?} -> {:?}",
            (x, y)
        );
        last = (x, y);
    }
}

#[test]
fn a_stale_world_placement_does_not_undo_an_accepted_walk() {
    // Arrange: walk 1000 -> 1100 with accepted checkpoints; the world
    // projection still reports the placement it got on entering the map.
    let mut navigator = walking_to((1_100, 1_000), &[(1_100, 1_000)]);
    for _ in 0..40 {
        for command in navigator.tick(0.05, 4) {
            if let NavCommand::Move { x, y } = command {
                navigator.on_move_result(x, y, true);
            }
        }
    }

    // Act
    navigator.observe_placement(MAP, (1_000.0, 1_000.0));
    let start = navigator.travel("药店", (1_300.0, 1_000.0), None);

    // Assert: the next path starts where the walk ended, not at the spawn.
    let request = start.iter().find_map(|c| match c {
        NavCommand::RequestPath { start, .. } => Some(*start),
        _ => None,
    });
    assert_eq!(request.map(|(x, _)| x), Some(1_100));
}

#[test]
fn an_explicit_placement_back_to_the_walk_start_is_adopted() {
    // Arrange: an accepted walk 1000 -> 1100; the world still reports 1000.
    let mut navigator = walking_to((1_100, 1_000), &[(1_100, 1_000)]);
    for _ in 0..40 {
        for command in navigator.tick(0.05, 4) {
            if let NavCommand::Move { x, y } = command {
                navigator.on_move_result(x, y, true);
            }
        }
    }
    navigator.observe_placement(MAP, (1_000.0, 1_000.0));

    // Act: the server teleports the character back to exactly 1000.
    navigator.expect_placement();
    navigator.observe_placement(MAP, (1_000.0, 1_000.0));

    // Assert
    assert_eq!(navigator.position(), (1_000.0, 1_000.0));
}

#[test]
fn a_stalled_route_reasserts_run_and_position_once_until_confirmed() {
    let mut nav = walking_to((1_320, 1_000), &[(1_320, 1_000)]);
    nav.tick(0.04, 4);
    let sent: Vec<_> = (0..300).flat_map(|_| nav.tick(0.02, 4)).collect();
    let retries: Vec<_> = sent
        .windows(2)
        .filter(|pair| matches!(pair, [NavCommand::Run { .. }, NavCommand::Move { .. }]))
        .collect();
    assert_eq!(retries.len(), 1);
    let NavCommand::Move { x, y } = retries[0][1] else {
        unreachable!()
    };
    assert_eq!(nav.position(), (f32::from(x), f32::from(y)));
    assert!(x <= 1_220);
    nav.on_move_result(x, y, true);
    for _ in 0..30 {
        nav.tick(0.04, 4);
    }
    assert_eq!(nav.position(), (1_320.0, 1_000.0));
}
