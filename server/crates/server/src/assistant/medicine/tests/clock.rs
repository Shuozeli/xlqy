use super::super::*;

#[test]
fn first_callback_waits_one_second_from_initialization_not_a_unix_boundary() {
    // Arrange
    let mut clock = MainLoopClock::default();
    // Act
    let ticks = [750, 1_000, 1_749, 1_750, 1_999, 2_749, 2_750].map(|now| clock.advance(now));
    // Assert
    assert_eq!(ticks, [None, None, None, Some(1), None, None, Some(2)]);
}

#[test]
fn delayed_delivery_counts_one_callback_without_catchup_burst() {
    // Arrange
    let mut clock = MainLoopClock::default();
    // Act
    let ticks = [0, 1_000, 20_000, 20_000, 20_999, 21_000].map(|now| clock.advance(now));
    // Assert
    assert_eq!(ticks, [None, Some(1), Some(2), None, None, Some(3)]);
}

#[test]
fn backward_clock_and_overflow_do_not_replay_callbacks() {
    // Arrange
    let mut clock = MainLoopClock::default();
    // Act
    let ticks = [5_000, 6_000, 0, 6_999, u64::MAX, u64::MAX].map(|now| clock.advance(now));
    // Assert
    assert_eq!(ticks, [None, Some(1), None, None, Some(2), None]);
}

#[test]
fn disabled_protection_does_not_reset_the_shared_phase() {
    // Arrange
    let mut clock = MainLoopClock::default();
    clock.advance(0);
    let mut config = Config::default();
    let mut observations = Vec::new();
    // Act: first three callbacks occur while disabled; changing config is not
    // a clock reset. Neither assistant running state nor last-use time is input.
    for second in 1..=4 {
        if second == 4 {
            config.enabled = true;
            config.life.enabled = true;
        }
        let timer = clock.advance(second * 1_000).unwrap();
        observations.push(select(
            &config,
            timer,
            &Observation::default(),
            &Default::default(),
        ));
    }
    // Assert
    assert_eq!(
        observations,
        [
            Decision::Disabled,
            Decision::Disabled,
            Decision::Disabled,
            Decision::Healthy
        ]
    );
}
