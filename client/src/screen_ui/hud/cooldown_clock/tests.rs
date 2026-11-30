use super::CooldownClock;

const FRAMES: usize = 56;

#[test]
fn half_way_through_the_interval_draws_the_half_sweep() {
    // Arrange: a 10 s skill used at t=0.
    let mut clock = CooldownClock::default();
    clock.frame(10, 10, 0.0, FRAMES);

    // Act: 5 s later, the server still reports 5 whole seconds.
    let frame = clock.frame(5, 10, 5.0, FRAMES);

    // Assert: 31 - 31 * 125 / 250 = 15.5 -> 15.
    assert_eq!(frame, Some(15));
}

#[test]
fn the_sweep_moves_between_server_seconds() {
    // Arrange
    let mut clock = CooldownClock::default();
    clock.frame(10, 10, 0.0, FRAMES);

    // Act: 0.4 s apart within the same server second.
    let early = clock.frame(10, 10, 0.2, FRAMES);
    let later = clock.frame(10, 10, 0.6, FRAMES);

    // Assert
    assert!(later > early, "{early:?} -> {later:?}");
}

#[test]
fn a_just_used_skill_starts_at_frame_zero() {
    // Arrange
    let mut clock = CooldownClock::default();

    // Act
    let frame = clock.frame(8, 8, 3.0, FRAMES);

    // Assert
    assert_eq!(frame, Some(0));
}

#[test]
fn the_local_countdown_never_runs_above_the_server_timer() {
    // Arrange: the clock started late, so locally 9 s remain.
    let mut clock = CooldownClock::default();
    clock.frame(10, 10, 0.0, FRAMES);

    // Act: the server already says 2 s at t=1.
    let frame = clock.frame(2, 10, 1.0, FRAMES);

    // Assert: clamped to 2 s left -> 31 - 31 * 50 / 250 = 24.8 -> 24.
    assert_eq!(frame, Some(24));
}

#[test]
fn reaching_zero_plays_the_ready_flash_then_stops() {
    // Arrange
    let mut clock = CooldownClock::default();
    clock.frame(1, 1, 0.0, FRAMES);

    // Act
    let first = clock.frame(0, 1, 1.0, FRAMES);
    let mid = clock.frame(0, 1, 1.4, FRAMES);
    let after = clock.frame(0, 1, 2.5, FRAMES);

    // Assert: frames 31.. at 25 fps, gone after the last frame.
    assert_eq!(first, Some(31));
    assert_eq!(mid, Some(41));
    assert_eq!(after, None);
}

#[test]
fn a_skill_that_was_never_cooling_draws_nothing() {
    // Arrange
    let mut clock = CooldownClock::default();

    // Act
    let frame = clock.frame(0, 10, 0.0, FRAMES);

    // Assert
    assert_eq!(frame, None);
}

#[test]
fn recasting_during_the_flash_restarts_the_sweep() {
    // Arrange
    let mut clock = CooldownClock::default();
    clock.frame(1, 5, 0.0, FRAMES);
    clock.frame(0, 5, 1.0, FRAMES);

    // Act
    let frame = clock.frame(5, 5, 1.2, FRAMES);

    // Assert
    assert_eq!(frame, Some(0));
}

#[test]
fn a_life_skill_proficiency_gain_plays_the_ready_flash_without_an_interval() {
    // Arrange: 采矿 has no 间隔时间; the first draw only records its progress.
    let mut clock = CooldownClock::default();
    clock.observe_progress((3, 120), 0.0);
    let idle = clock.frame(0, 0, 0.0, FRAMES);

    // Act: a successful dig sends NM_EQUIP_SKILL with the gained 熟练度.
    clock.observe_progress((3, 124), 1.0);
    let first = clock.frame(0, 0, 1.0, FRAMES);
    let mid = clock.frame(0, 0, 1.4, FRAMES);
    let after = clock.frame(0, 0, 2.0, FRAMES);

    // Assert: KmSkill::DrawQuick frames 31..55 at 25 fps, then nothing.
    assert_eq!(idle, None);
    assert_eq!((first, mid, after), (Some(31), Some(41), None));
}

#[test]
fn the_first_observation_of_a_slot_does_not_flash() {
    // Arrange
    let mut clock = CooldownClock::default();

    // Act
    clock.observe_progress((5, 900), 0.0);
    let frame = clock.frame(0, 0, 0.0, FRAMES);

    // Assert
    assert_eq!(frame, None);
}

#[test]
fn an_unchanged_skill_update_does_not_flash_again() {
    // Arrange
    let mut clock = CooldownClock::default();
    clock.observe_progress((3, 124), 0.0);

    // Act: the same entry is re-sent because another skill changed.
    clock.observe_progress((3, 124), 1.0);
    let frame = clock.frame(0, 0, 1.0, FRAMES);

    // Assert
    assert_eq!(frame, None);
}
