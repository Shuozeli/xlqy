use glam::Vec2;

use super::standing;
use crate::cast::{next_step, CastIntent, IntentStep, INTENT_TIMEOUT_MS};

fn running() -> crate::Walker {
    let mut walker = standing(Vec2::new(500.0, 500.0));
    walker.run_active = true;
    walker.moving = true;
    walker.target = Some(Vec2::new(564.0, 500.0));
    walker
}

#[test]
fn a_press_while_running_waits_for_the_stand() {
    // Arrange
    let mut intent = CastIntent::new("s1", None, 1_000);

    // Act
    let step = next_step(&mut intent, &running(), false, 1_100);

    // Assert
    assert_eq!(step, IntentStep::Wait);
}

#[test]
fn once_standing_on_foot_the_cast_fires() {
    // Arrange
    let mut intent = CastIntent::new("s1", None, 1_000);

    // Act
    let step = next_step(
        &mut intent,
        &standing(Vec2::new(564.0, 500.0)),
        false,
        1_300,
    );

    // Assert
    assert_eq!(step, IntentStep::Fire);
}

#[test]
fn a_mounted_press_dismounts_once_then_waits_for_the_ack() {
    // Arrange
    let mut intent = CastIntent::new("s1", None, 1_000);
    let walker = standing(Vec2::new(564.0, 500.0));

    // Act
    let first = next_step(&mut intent, &walker, true, 1_010);
    let second = next_step(&mut intent, &walker, true, 1_050);
    let acknowledged = next_step(&mut intent, &walker, false, 1_400);

    // Assert
    assert_eq!(
        (first, second, acknowledged),
        (IntentStep::Dismount, IntentStep::Wait, IntentStep::Fire)
    );
}

#[test]
fn a_running_mounted_press_stops_before_it_dismounts() {
    // Arrange
    let mut intent = CastIntent::new("s1", None, 1_000);

    // Act
    let step = next_step(&mut intent, &running(), true, 1_010);

    // Assert
    assert_eq!(step, IntentStep::Wait);
    assert!(!intent.dismount_sent);
}

#[test]
fn a_stop_that_never_completes_expires() {
    // Arrange
    let mut intent = CastIntent::new("s1", None, 1_000);

    // Act
    let step = next_step(&mut intent, &running(), false, 1_000 + INTENT_TIMEOUT_MS);

    // Assert
    assert_eq!(step, IntentStep::Expired);
}
