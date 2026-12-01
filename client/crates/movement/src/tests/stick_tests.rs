use glam::Vec2;

use super::grid;
use crate::stick::{
    should_reaim, stick_destination, StickAim, STICK_MIN_REAIM_MS, STICK_REACH, STICK_RETARGET_MS,
};

#[test]
fn an_open_stick_aims_the_full_reach_along_the_ray() {
    // Arrange
    let grid = grid(40, 80, &[]);
    let from = Vec2::new(640.0, 1_280.0);

    // Act
    let destination = stick_destination(&grid, from, Vec2::new(1.0, 0.0), STICK_REACH, false);

    // Assert
    let destination = destination.expect("walkable ray");
    assert!(
        (destination.distance(from) - STICK_REACH).abs() <= 8.0,
        "{destination}"
    );
    assert!((destination.y - from.y).abs() < 1.0);
}

#[test]
fn a_wall_ahead_clamps_the_aim_to_the_last_walkable_point() {
    // Arrange: a wall column at x 768..832 (col 12) across every row.
    let wall: Vec<_> = (0..80).map(|row| (12, row)).collect();
    let grid = grid(40, 80, &wall);
    let from = Vec2::new(640.0, 1_280.0);

    // Act
    let destination = stick_destination(&grid, from, Vec2::new(1.0, 0.0), STICK_REACH, false)
        .expect("walkable short of the wall");

    // Assert: stops before the wall cell, beyond the start.
    assert!(
        destination.x < 768.0 && destination.x > from.x + 60.0,
        "{destination}"
    );
    assert!(grid.is_passable(destination.x as u16, destination.y as u16, false));
}

#[test]
fn a_stick_into_a_wall_slides_along_it() {
    // Arrange: a wall row just above the hero (row 39, y 1248..1280).
    let wall: Vec<_> = (0..40).map(|col| (col, 39)).collect();
    let grid = grid(40, 80, &wall);
    let from = Vec2::new(640.0, 1_296.0);

    // Act: pushed straight up and slightly right.
    let destination = stick_destination(
        &grid,
        from,
        Vec2::new(0.25, -1.0).normalize(),
        STICK_REACH,
        false,
    )
    .expect("a slide along the wall");

    // Assert: it moves, to the right, staying below the wall.
    assert!(destination.x > from.x + 32.0, "{destination}");
    assert!(destination.y >= 1_280.0);
}

#[test]
fn a_boxed_in_hero_gets_no_destination() {
    // Arrange: every neighbour of cell (10, 40) is blocked.
    let mut blocked = Vec::new();
    for col in 9..=11 {
        for row in 39..=41 {
            if (col, row) != (10, 40) {
                blocked.push((col, row));
            }
        }
    }
    let grid = grid(40, 80, &blocked);

    // Act
    let destination = stick_destination(
        &grid,
        Vec2::new(672.0, 1_296.0),
        Vec2::X,
        STICK_REACH,
        false,
    );

    // Assert
    assert_eq!(destination, None);
}

#[test]
fn a_held_direction_reaims_only_after_the_interval() {
    // Arrange
    let aim = StickAim {
        direction: Vec2::X,
        destination: Vec2::new(960.0, 1_280.0),
        aimed_ms: 1_000,
    };
    let hero = Vec2::new(700.0, 1_280.0);

    // Act
    let early = should_reaim(Some(&aim), Vec2::X, hero, 1_000 + STICK_RETARGET_MS - 1);
    let due = should_reaim(Some(&aim), Vec2::X, hero, 1_000 + STICK_RETARGET_MS);

    // Assert
    assert!(!early);
    assert!(due);
}

#[test]
fn nearing_the_aimed_point_reaims_before_the_interval() {
    // Arrange
    let aim = StickAim {
        direction: Vec2::X,
        destination: Vec2::new(960.0, 1_280.0),
        aimed_ms: 1_000,
    };

    // Act
    let near = should_reaim(Some(&aim), Vec2::X, Vec2::new(900.0, 1_280.0), 1_200);

    // Assert
    assert!(near);
}

#[test]
fn a_turn_or_a_first_push_reaims_at_once() {
    // Arrange
    let aim = StickAim {
        direction: Vec2::X,
        destination: Vec2::new(960.0, 1_280.0),
        aimed_ms: 1_000,
    };
    let hero = Vec2::new(700.0, 1_280.0);

    // Act
    let turned = should_reaim(Some(&aim), Vec2::Y, hero, 1_000 + STICK_MIN_REAIM_MS);
    let jitter = should_reaim(Some(&aim), Vec2::Y, hero, 1_000 + STICK_MIN_REAIM_MS - 1);
    let first = should_reaim(None, Vec2::X, hero, 1_010);

    // Assert
    assert!(turned && first);
    assert!(!jitter);
}

#[test]
fn a_push_straight_into_an_adjacent_wall_stays_put() {
    // Arrange: a wall row just above the hero (row 39, y 1248..1280).
    let wall: Vec<_> = (0..40).map(|col| (col, 39)).collect();
    let grid = grid(40, 80, &wall);

    // Act
    let destination = stick_destination(
        &grid,
        Vec2::new(640.0, 1_288.0),
        Vec2::new(0.0, -1.0),
        STICK_REACH,
        false,
    );

    // Assert
    assert_eq!(destination, None);
}
