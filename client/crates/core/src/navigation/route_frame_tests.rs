use super::{advance_route_frame, RouteFrameInput, MOVE_LEASH};

fn input(position: (f32, f32), target: (f32, f32), seconds: f32) -> RouteFrameInput {
    RouteFrameInput {
        position,
        target,
        speed: 4,
        tick_carry: 0.0,
        frame_seconds: seconds,
        last_server: position,
    }
}

#[test]
fn one_tick_moves_speed_times_two_on_x_and_speed_on_y() {
    // Arrange
    let frame_input = input((1_000.0, 1_000.0), (2_000.0, 2_000.0), 0.040);

    // Act
    let frame = advance_route_frame(frame_input);

    // Assert
    assert_eq!(frame.position, (1_008.0, 1_004.0));
    assert!(frame.moving && frame.stepped && !frame.reached);
    assert!(frame.tick_carry.abs() < 1e-6);
}

#[test]
fn a_long_suspended_frame_is_capped_at_five_ticks() {
    // Arrange
    let frame_input = input((1_000.0, 1_000.0), (2_000.0, 1_000.0), 10.0);

    // Act
    let frame = advance_route_frame(frame_input);

    // Assert
    assert_eq!(frame.position, (1_040.0, 1_000.0));
    assert!((frame.movement_seconds - 0.2).abs() < 1e-6);
}

#[test]
fn reaching_the_waypoint_keeps_the_unspent_ticks() {
    // Arrange
    let frame_input = input((1_000.0, 1_000.0), (1_008.0, 1_000.0), 0.120);

    // Act
    let frame = advance_route_frame(frame_input);

    // Assert
    assert!(frame.reached && !frame.moving);
    assert_eq!(frame.position, (1_008.0, 1_000.0));
    assert!((frame.tick_carry - 0.080).abs() < 1e-4);
}

#[test]
fn the_walker_holds_at_the_leash_without_confirmation() {
    // Arrange
    let mut frame_input = input((1_000.0 + MOVE_LEASH, 1_000.0), (3_000.0, 1_000.0), 0.040);
    frame_input.last_server = (1_000.0, 1_000.0);

    // Act
    let frame = advance_route_frame(frame_input);

    // Assert
    assert_eq!(frame.position, frame_input.position);
    assert!(frame.stepped && !frame.moving && !frame.reached);
}

#[test]
fn held_retry_is_edge_triggered_across_slow_frames_and_very_long_stalls() {
    use super::route_frame::{RunHold, LEASH_RETRY_TICKS};
    for delta in [1, 4, u32::MAX] {
        let before = RunHold::default().waiting(LEASH_RETRY_TICKS - 1);
        assert!(!before.retry);
        assert!(!before.next.waiting(0).retry);
        assert!(!before.next.retarget().retry);
        let decision = before.next.waiting(delta);
        assert_eq!(before.next.waiting(delta), decision);
        assert!(decision.retry);
        let late = decision.next.waiting(u32::MAX);
        assert!(!late.retry);
        assert_eq!(late.next.ticks(), u32::MAX);
    }
}

#[test]
fn input_after_automatic_retry_is_immediate_then_coalesced_until_due() {
    use super::route_frame::{RunHold, LEASH_RETRY_TICKS};
    let held = RunHold::default().waiting(LEASH_RETRY_TICKS).next;
    let click = held.retarget();
    assert_eq!(held.retarget(), click);
    assert!(click.retry);
    assert!(!click.next.waiting(500).retry);
    let repeated = click.next.retarget();
    assert!(!repeated.retry);
    let early = repeated.next.waiting(LEASH_RETRY_TICKS - 1);
    assert!(!early.retry);
    let due = early.next.waiting(1);
    assert!(due.retry);
    assert!(!due.next.waiting(500).retry);
}

#[test]
fn a_fast_mount_uses_the_same_confirmation_distance_in_text_navigation() {
    use super::route_frame::prediction_limit;
    assert_eq!(prediction_limit(1), 220.0);
    assert_eq!(prediction_limit(9), 495.0);
    let mut rider = input((1_468.0, 1_000.0), (3_000.0, 1_000.0), 0.040);
    rider.last_server = (1_000.0, 1_000.0);
    rider.speed = 9;
    let step = advance_route_frame(rider);
    assert_eq!(step.position.0, 1_486.0);
    rider.position = step.position;
    assert_eq!(advance_route_frame(rider).held_ticks, 1);
}
