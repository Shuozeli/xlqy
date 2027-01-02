use super::*;
use crate::navigation::source_path::ObstacleClass;

fn request(dest: (i32, i32)) -> JumpRequest {
    JumpRequest {
        from: (320, 320),
        dest,
        pose: JumpPose::StandOrRun,
        cooling_down: false,
        mounted: false,
        rooted: false,
        stunned: false,
        thew: 100,
    }
}

fn open(_: i32, _: i32) -> ObstacleClass {
    ObstacleClass::Passable
}

/// `class` where `at` holds, open ground elsewhere.
fn ground(
    class: ObstacleClass,
    at: impl Fn(i32, i32) -> bool,
) -> impl Fn(i32, i32) -> ObstacleClass {
    move |x, y| {
        if at(x, y) {
            class
        } else {
            ObstacleClass::Passable
        }
    }
}

fn fly(flight: &mut JumpFlight) -> Vec<JumpTick> {
    (0..JUMP_FLIGHT_TICKS).map(|_| flight.tick()).collect()
}

#[test]
fn a_clear_jump_within_range_is_accepted() {
    // Arrange
    let jump = request((520, 320));

    // Act
    let flight = check_jump(&jump, open);

    // Assert
    let flight = flight.unwrap();
    assert_eq!((flight.origin(), flight.dest()), ((320, 320), (520, 320)));
}

#[test]
fn every_source_refusal_is_reported_in_do_jump_order() {
    let cases: [(fn(&mut JumpRequest), JumpRefusal); 9] = [
        (|r| r.cooling_down = true, JumpRefusal::Cooldown),
        (|r| r.mounted = true, JumpRefusal::Mounted),
        (|r| r.rooted = true, JumpRefusal::Rooted),
        (|r| r.stunned = true, JumpRefusal::Stunned),
        (|r| r.pose = JumpPose::Busy, JumpRefusal::Busy),
        (|r| r.dest = r.from, JumpRefusal::NoDistance),
        (|r| r.dest = (320, 600), JumpRefusal::TooFar),
        (|r| r.thew = 19, JumpRefusal::Stamina),
        (
            |r| {
                r.cooling_down = true;
                r.thew = 0;
            },
            JumpRefusal::Cooldown,
        ),
    ];
    for (setup, expected) in cases {
        // Arrange
        let mut jump = request((520, 320));
        setup(&mut jump);

        // Act
        let refusal = check_jump(&jump, open).unwrap_err();

        // Assert
        assert_eq!(refusal, expected);
    }
}

#[test]
fn a_blocked_landing_point_refuses_the_jump() {
    // Arrange
    let jump = request((520, 320));

    // Act
    let refusals = [ObstacleClass::LowObstacle, ObstacleClass::MapObstacle]
        .map(|class| check_jump(&jump, ground(class, |x, y| (x, y) == (520, 320))));

    // Assert
    assert_eq!(
        refusals,
        [Err(JumpRefusal::Blocked), Err(JumpRefusal::Blocked)]
    );
}

#[test]
fn an_obstacle_on_the_straight_path_refuses_the_jump() {
    // Arrange
    let jump = request((520, 320));

    // Act
    let refusal = check_jump(
        &jump,
        ground(ObstacleClass::MapObstacle, |x, _| (400..410).contains(&x)),
    );

    // Assert
    assert_eq!(refusal, Err(JumpRefusal::Blocked));
}

#[test]
fn a_jump_passes_over_a_low_obstacle() {
    // Arrange
    let jump = request((520, 320));

    // Act
    let flight = check_jump(
        &jump,
        ground(ObstacleClass::LowObstacle, |x, _| (400..410).contains(&x)),
    );

    // Assert
    assert!(flight.is_ok());
}

#[test]
fn only_the_stamina_refusal_has_source_text() {
    // Arrange
    let refusals = [
        JumpRefusal::Stamina,
        JumpRefusal::Cooldown,
        JumpRefusal::TooFar,
    ];

    // Act
    let texts = refusals.map(JumpRefusal::system_text);

    // Assert
    assert_eq!(texts, [Some("体力不足"), None, None]);
}

#[test]
fn the_arc_lifts_by_dy_times_sixteen_on_frames_two_to_eight() {
    // Arrange
    let mut flight = JumpFlight::new((0, 0), (800, 0)).unwrap();

    // Act: a frame lands every second tick.
    let ticks = fly(&mut flight);

    // Assert
    let heights: Vec<i32> = ticks.iter().skip(1).step_by(2).map(|tick| tick.z).collect();
    assert_eq!(heights, [0, 32, 48, 64, 48, 32, 16, 0, 0, 0]);
}

#[test]
fn the_flight_moves_an_eighth_per_frame_and_lands_at_seven_eighths() {
    // Arrange
    let mut flight = JumpFlight::new((0, 0), (400, 0)).unwrap();

    // Act
    let ticks = fly(&mut flight);

    // Assert: frame f moves to the frame f-1 offset of Dt/8 = 50.
    let xs: Vec<i32> = ticks
        .iter()
        .skip(1)
        .step_by(2)
        .map(|tick| tick.position.0)
        .collect();
    assert_eq!(xs, [0, 50, 100, 150, 200, 250, 300, 350, 350, 350]);
    assert_eq!(flight.landing(), (350, 0));
    assert!(ticks.last().unwrap().landed);
    assert!(!ticks[JUMP_FLIGHT_TICKS as usize - 2].landed);
}

#[test]
fn checkpoints_follow_the_sixty_four_unit_cadence_and_end_on_the_landing() {
    // Arrange
    let mut flight = JumpFlight::new((0, 0), (400, 0)).unwrap();

    // Act
    let checkpoints: Vec<(i32, i32)> = fly(&mut flight)
        .iter()
        .filter_map(|tick| tick.checkpoint)
        .collect();

    // Assert
    assert_eq!(checkpoints, [(100, 0), (200, 0), (300, 0), (350, 0)]);
}

#[test]
fn vertical_checkpoints_use_the_thirty_two_unit_cadence() {
    // Arrange: Dt = sqrt(4·200²) = 400, so each frame moves 25 in y.
    let mut flight = JumpFlight::new((0, 0), (0, 200)).unwrap();

    // Act
    let checkpoints: Vec<(i32, i32)> = fly(&mut flight)
        .iter()
        .filter_map(|tick| tick.checkpoint)
        .collect();

    // Assert
    assert_eq!(checkpoints, [(0, 50), (0, 100), (0, 150), (0, 175)]);
}

#[test]
fn a_landed_flight_stays_put_without_more_checkpoints() {
    // Arrange
    let mut flight = JumpFlight::new((0, 0), (400, 0)).unwrap();
    fly(&mut flight);

    // Act
    let tick = flight.tick();

    // Assert
    assert_eq!(
        tick,
        JumpTick {
            position: (350, 0),
            z: 0,
            checkpoint: None,
            landed: true
        }
    );
}

#[test]
fn a_remote_jump_replays_from_its_elapsed_ticks() {
    // Arrange
    let (origin, dest) = ((100, 100), (500, 100));

    // Act
    let flight = JumpFlight::after_ticks(origin, dest, 8).unwrap();

    // Assert: four frames: frame 4 sits at the frame-3 offset.
    assert_eq!(flight.position(), (250, 100));
    assert_eq!(flight.z(), 64);
    assert!(!flight.landed());
}

#[test]
fn a_zero_length_flight_is_not_built() {
    // Arrange
    let point = (10, 10);

    // Act
    let flight = JumpFlight::new(point, point);

    // Assert
    assert!(flight.is_none());
    assert!(JumpFlight::after_ticks(point, point, 3).is_none());
}

#[test]
fn source_distance_weights_vertical_travel_twice() {
    // Arrange
    let (dx, dy) = (300, 200);

    // Act
    let distance = source_distance(dx, dy);

    // Assert
    assert_eq!(distance, 500);
}

#[test]
fn jump_checks_the_last_flight_frame_and_allows_escape_from_an_island() {
    use ObstacleClass::LowObstacle;
    let jump = request((640, 320));
    assert_eq!(check_jump(&jump, open).unwrap().landing(), (600, 320));
    let water = ground(LowObstacle, |x, _| x / 64 == 9);
    assert_eq!(check_jump(&jump, water).unwrap_err(), JumpRefusal::Blocked);

    let island = ground(LowObstacle, |x, y| {
        let (c, r) = (x / 64, y / 32);
        (7..=9).contains(&c) && (9..=11).contains(&r) && (c, r) != (8, 10)
    });
    let mut onto = request((570, 320));
    assert_eq!(check_jump(&onto, &island).unwrap_err(), JumpRefusal::Blocked);
    std::mem::swap(&mut onto.from, &mut onto.dest);
    assert!(check_jump(&onto, island).is_ok());
}
