//! `KmFallItem` particle model behavior (FallItem.cpp Start/Running/Draw).

use super::model::*;

fn start(mode: FallMode, max_fall: i32, speed: i32, timer_seconds: i32) -> FallStart {
    FallStart {
        mode,
        image: 0,
        frame_count: 10,
        max_fall,
        speed,
        timer_seconds,
    }
}

fn started(mode: FallMode, max_fall: i32, speed: i32, timer_seconds: i32) -> FallLayer {
    let mut layer = FallLayer::new(SourceRandom::new(7));
    layer.start(start(mode, max_fall, speed, timer_seconds), (0, 0));
    layer
}

/// The source horizontal wrap: past 800 re-enters from the left edge.
fn wrapped(x: i32) -> i32 {
    if x > 800 {
        x - 800
    } else {
        x
    }
}

fn one(mode: FallMode, speed: i32) -> FallItem {
    let layer = started(mode, 1, speed, 30);
    layer.items()[0].clone()
}

#[test]
fn start_spawns_particles_above_the_800_by_600_screen() {
    // Arrange
    let mut layer = FallLayer::new(SourceRandom::new(3));

    // Act
    layer.start(start(FallMode::Drifting, 180, 1, 30), (0, 0));

    // Assert
    assert!(layer.started());
    assert_eq!(layer.items().len(), 180);
    for item in layer.items() {
        assert!((0..800 + 16).contains(&item.x));
        assert!((-600..0).contains(&item.y));
        assert!((0..10).contains(&item.frame));
        assert_eq!(item.alpha, OPAQUE_ALPHA);
    }
}

#[test]
fn particle_life_is_gm_random_five_to_the_layer_timer() {
    // Arrange
    let mut random = SourceRandom::new(11);
    let draws = (0..500)
        .map(|_| random.gm_random(5, 30))
        .collect::<Vec<_>>();

    // Act
    let layer = started(FallMode::Vertical, 200, 1, 30);

    // Assert
    assert!(draws.iter().all(|life| (5..=30).contains(life)));
    assert!(layer
        .items()
        .iter()
        .all(|item| (5..=30).contains(&item.life)));
}

#[test]
fn gm_random_raises_a_smaller_max_to_min() {
    // Arrange
    let mut random = SourceRandom::new(5);

    // Act
    let value = random.gm_random(5, 0);

    // Assert
    assert_eq!(value, 5);
}

#[test]
fn vertical_particles_fall_straight_down_by_their_speed() {
    // Arrange
    let mut layer = started(FallMode::Vertical, 1, 3, 30);
    let before = layer.items()[0].clone();

    // Act
    layer.running((0, 0));

    // Assert
    let after = &layer.items()[0];
    assert_eq!((after.x, after.y), (wrapped(before.x), before.y + 3));
}

#[test]
fn diagonal_particles_move_right_and_down_by_their_speed() {
    // Arrange
    let mut layer = started(FallMode::Diagonal, 1, 2, 30);
    let before = layer.items()[0].clone();

    // Act
    layer.running((0, 0));

    // Assert
    let after = &layer.items()[0];
    assert_eq!(after.y, before.y + 2);
    assert_eq!(after.x, wrapped(before.x + 2));
}

#[test]
fn drifting_particles_pick_a_random_wave_within_their_speed_on_frame_steps() {
    // Arrange
    let mut layer = started(FallMode::Drifting, 1, 4, 30);
    let mut waves = Vec::new();

    // Act: `Timer++ > Interval(2)` steps the frame on every fourth tick.
    for _ in 0..40 {
        layer.running((0, 0));
        waves.push(layer.items()[0].wave);
    }

    // Assert
    assert!(waves.iter().all(|wave| (-4..=4).contains(wave)));
    assert!(waves[..3].iter().all(|wave| *wave == 0));
    assert_eq!(one(FallMode::Drifting, 4).wave, 0);
}

#[test]
fn frames_advance_once_every_four_ticks_and_wrap() {
    // Arrange
    let mut layer = started(FallMode::Vertical, 1, 0, 30);
    let first = layer.items()[0].frame;

    // Act
    let mut frames = Vec::new();
    for _ in 0..8 {
        layer.running((0, 0));
        frames.push(layer.items()[0].frame);
    }

    // Assert
    let next = (first + 1) % 10;
    let after = (first + 2) % 10;
    assert_eq!(frames, [first, first, first, next, next, next, next, after]);
}

#[test]
fn particles_shift_with_camera_movement() {
    // Arrange
    let mut layer = started(FallMode::Vertical, 1, 0, 30);
    let before = layer.items()[0].clone();

    // Act: the screen origin moved 5 right and 7 down on the map.
    layer.running((5, 7));

    // Assert
    let after = &layer.items()[0];
    assert_eq!((after.x, after.y), (wrapped(before.x - 5), before.y - 7));
}

#[test]
fn ended_particles_fade_from_thirty_to_zero_and_are_then_deleted() {
    // Arrange: a 1-particle layer whose shared timer drains on the first second.
    let mut layer = started(FallMode::Vertical, 1, 0, 0);
    let mut alphas = Vec::new();

    // Act
    for _ in 0..(25 * 40) {
        layer.running((0, 0));
        if let Some(item) = layer.items().first() {
            alphas.push(item.alpha);
        }
        if !layer.started() {
            break;
        }
    }

    // Assert
    let first_fade = alphas
        .iter()
        .position(|alpha| *alpha < OPAQUE_ALPHA)
        .unwrap();
    assert_eq!(alphas[first_fade], OPAQUE_ALPHA - 1);
    assert!(alphas[first_fade..]
        .windows(2)
        .all(|pair| pair[1] <= pair[0]));
    assert!(alphas.contains(&1));
    assert!(!layer.started(), "the last deletion stops the layer");
    assert!(layer.items().is_empty());
}

#[test]
fn draw_skips_fully_faded_particles() {
    // Arrange
    let mut layer = started(FallMode::Vertical, 3, 0, 30);
    let total = layer.items().len();

    // Act
    let visible = layer.visible().count();
    layer.stop();

    // Assert
    assert_eq!(visible, total);
    assert_eq!(layer.visible().count(), 0);
}

#[test]
fn a_second_start_adds_to_the_running_layer() {
    // Arrange
    let mut layer = started(FallMode::Vertical, 4, 1, 30);

    // Act
    layer.start(start(FallMode::Diagonal, 6, 1, 30), (0, 0));

    // Assert
    assert_eq!(layer.items().len(), 10);
}

#[test]
fn unknown_source_motion_values_do_not_move() {
    // Arrange / Act
    let mode = FallMode::from_source(7);

    // Assert
    assert_eq!(mode, FallMode::Still);
    assert_eq!(FallMode::from_source(2), FallMode::Drifting);
}
