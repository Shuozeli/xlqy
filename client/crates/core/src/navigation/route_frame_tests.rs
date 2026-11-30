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
