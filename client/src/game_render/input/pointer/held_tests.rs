use super::held::{pointer_offset, FollowGate, HeldRun, REPEAT_MS};
use bevy::prelude::*;

const OPEN: FollowGate = FollowGate {
    trading: false,
    blocked: false,
};

fn held_from(now_ms: u64, offset: Vec2) -> HeldRun {
    let mut held = HeldRun::default();
    held.press();
    held.start(now_ms, offset);
    held
}

#[test]
fn holding_repeats_the_run_every_480_ms_toward_the_latest_pointer() {
    // Arrange
    let mut held = held_from(1_000, Vec2::new(10.0, 0.0));
    held.set_offset(Vec2::new(-50.0, 20.0));

    // Act
    let early = held.tick(1_000 + REPEAT_MS - 1, OPEN);
    let due = held.tick(1_000 + REPEAT_MS, OPEN);
    let again = held.tick(1_000 + REPEAT_MS + 1, OPEN);

    // Assert
    assert_eq!(early, None);
    assert_eq!(due, Some(Vec2::new(-50.0, 20.0)));
    assert_eq!(again, None);
}

#[test]
fn more_than_three_repeats_switch_on_always_run_which_survives_release() {
    // Arrange
    let mut held = held_from(0, Vec2::ZERO);
    for step in 1..=3 {
        held.tick(step * REPEAT_MS, OPEN);
    }
    let before = held.always_run();

    // Act
    held.tick(4 * REPEAT_MS, OPEN);
    held.release();

    // Assert
    assert!(!before);
    assert!(held.always_run());
    assert!(held.following());
    assert!(held.tick(5 * REPEAT_MS, OPEN).is_some());
}

#[test]
fn a_short_hold_stops_following_on_release() {
    // Arrange
    let mut held = held_from(0, Vec2::ZERO);
    held.tick(REPEAT_MS, OPEN);

    // Act
    held.release();

    // Assert
    assert!(!held.following());
    assert_eq!(held.tick(2 * REPEAT_MS, OPEN), None);
}

#[test]
fn the_next_mouse_press_clears_always_run() {
    // Arrange
    let mut held = HeldRun::default();
    held.toggle_always_run();

    // Act
    held.press();

    // Assert
    assert!(!held.always_run());
    assert!(!held.following());
}

#[test]
fn x_toggles_always_run_and_follows_on_the_next_timer_pass() {
    // Arrange
    let mut held = HeldRun::default();
    held.set_offset(Vec2::new(30.0, -10.0));

    // Act
    held.toggle_always_run();
    let first = held.tick(5, OPEN);
    held.toggle_always_run();
    let after_off = held.tick(5 + REPEAT_MS, OPEN);

    // Assert
    assert_eq!(first, Some(Vec2::new(30.0, -10.0)));
    assert_eq!(after_off, None);
    assert!(!held.following());
}

#[test]
fn trading_windows_clear_both_held_and_always_run() {
    // Arrange
    let mut held = held_from(0, Vec2::ZERO);
    held.toggle_always_run();
    let gate = FollowGate {
        trading: true,
        blocked: false,
    };

    // Act
    let step = held.tick(REPEAT_MS, gate);

    // Assert
    assert_eq!(step, None);
    assert!(!held.following());
}

#[test]
fn captured_ui_skips_a_repeat_without_counting_it() {
    // Arrange
    let mut held = held_from(0, Vec2::ZERO);
    let blocked = FollowGate {
        trading: false,
        blocked: true,
    };
    for step in 1..=6 {
        held.tick(step * REPEAT_MS, blocked);
    }

    // Act
    let resumed = held.tick(7 * REPEAT_MS, OPEN);

    // Assert
    assert!(resumed.is_some());
    assert!(!held.always_run());
    assert!(held.following());
}

#[test]
fn pointer_offset_is_source_pixels_from_the_camera_clamped_to_the_canvas() {
    // Arrange
    let window = Window {
        resolution: (800, 600).into(),
        ..Default::default()
    };

    // Act
    let inside = pointer_offset(&window, Vec2::new(500.0, 250.0), Default::default());
    let outside = pointer_offset(&window, Vec2::new(-100.0, 900.0), Default::default());

    // Assert
    assert_eq!(inside, Vec2::new(100.0, -50.0));
    assert_eq!(outside, Vec2::new(-400.0, 299.0));
}

#[test]
fn held_pointer_offset_follows_the_world_point_under_the_cursor_at_seventy_percent() {
    // Arrange
    let window = Window {
        resolution: (800, 600).into(),
        ..Default::default()
    };
    let view = crate::movement_sync::WorldView::for_map(0.7, 8_000.0, 8_000.0);

    // Act
    let offset = pointer_offset(&window, Vec2::new(540.0, 230.0), view);

    // Assert: 140 plane pixels right are 200 world pixels right at 70%.
    assert!(
        (offset - Vec2::new(200.0, -100.0)).length() < 1e-3,
        "{offset}"
    );
}

#[test]
fn an_ending_run_repeats_at_once_without_counting_as_a_timer_pass() {
    // Arrange
    let mut held = held_from(0, Vec2::new(90.0, 0.0));

    // Act
    let running = held.repeat(100, false, || OPEN);
    let ending = (0..6)
        .map(|step| held.repeat(100 + step, true, || OPEN))
        .collect::<Vec<_>>();
    let timer = held.repeat(REPEAT_MS, false, || OPEN);

    // Assert
    assert_eq!(running, None);
    assert_eq!(ending, [Some(Vec2::new(90.0, 0.0)); 6]);
    assert!(!held.always_run());
    assert!(timer.is_some());
}

#[test]
fn an_ending_run_does_not_continue_while_a_dialog_owns_the_pointer() {
    // Arrange
    let mut held = held_from(0, Vec2::new(90.0, 0.0));
    let blocked = FollowGate {
        trading: false,
        blocked: true,
    };

    // Act
    let offset = held.repeat(100, true, || blocked);

    // Assert
    assert_eq!(offset, None);
}
