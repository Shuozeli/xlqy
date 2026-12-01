use xlqy_core::SkillEntry;

use crate::cast::{CastClock, IN_FLIGHT_TIMEOUT_MS};

fn skill(cooldown: i64) -> SkillEntry {
    SkillEntry {
        skill_id: "s1".into(),
        name: "火球".into(),
        level: 1,
        cooldown,
        exp: 0,
    }
}

#[test]
fn a_pushed_cooldown_counts_down_locally_between_pushes() {
    // Arrange
    let mut clock = CastClock::default();
    clock.observe_skills(&[skill(3)], 10_000);

    // Act: the same value observed again a little later keeps the deadline.
    clock.observe_skills(&[skill(3)], 10_400);
    let remaining = clock.remaining_ms("s1", 10_500);

    // Assert
    assert_eq!(remaining, 2_500);
}

#[test]
fn a_changed_value_moves_the_deadline_and_zero_is_ready() {
    // Arrange
    let mut clock = CastClock::default();
    clock.observe_skills(&[skill(3)], 10_000);

    // Act
    clock.observe_skills(&[skill(2)], 11_200);
    let cooling = clock.remaining_ms("s1", 11_300);
    clock.observe_skills(&[skill(0)], 13_000);
    let ready = clock.remaining_ms("s1", 13_000);

    // Assert
    assert_eq!((cooling, ready), (1_900, 0));
}

#[test]
fn a_cast_stays_in_flight_until_its_outcome_or_timeout() {
    // Arrange
    let mut clock = CastClock::default();
    clock.begin("s1", 7, 5_000);

    // Act
    let flying = clock.in_flight(5_100).is_some();
    let timed_out = clock.in_flight(5_000 + IN_FLIGHT_TIMEOUT_MS).is_none();
    clock.settle(7);
    let settled = clock.in_flight(5_100).is_none();

    // Assert
    assert!(flying && timed_out && settled);
}

#[test]
fn the_accepted_cooldown_answers_the_cast_in_flight() {
    // Arrange
    let mut clock = CastClock::default();
    clock.observe_skills(&[skill(0)], 5_000);
    clock.begin("s1", 8, 5_000);

    // Act
    clock.observe_skills(&[skill(2)], 5_120);

    // Assert
    assert!(clock.in_flight(5_130).is_none());
    assert_eq!(clock.remaining_ms("s1", 5_120), 2_000);
}
