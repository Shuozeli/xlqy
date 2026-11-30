//! Source MainLoop runs once a second; session movement still runs every 100ms.
//! Use the same whole-second clock as SlotTimers. The first active observation
//! bootstraps the phase; later calls cannot replay a consumed second or burst
//! missed decisions after a stall. Config changes and start/stop do not reset it.

#[derive(Debug, Clone, Default)]
pub(super) struct DecisionClock {
    last_second: Option<u64>,
}

impl DecisionClock {
    pub(super) fn admit(&mut self, now_ms: u64) -> bool {
        let second = now_ms / 1_000;
        if self.last_second.is_some_and(|last| second <= last) {
            return false;
        }
        self.last_second = Some(second);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::DecisionClock;

    #[test]
    fn zero_is_a_valid_first_second_not_an_uninitialized_sentinel() {
        // Arrange
        let mut clock = DecisionClock::default();
        // Act
        let admitted = [0, 0, 100, 999, 1_000].map(|now| clock.admit(now));
        // Assert
        assert_eq!(admitted, [true, false, false, false, true]);
    }

    #[test]
    fn delayed_tick_keeps_the_global_second_phase() {
        // Arrange
        let mut clock = DecisionClock::default();
        // Act: no sliding one-second delay after a late callback.
        let admitted = [1_050, 1_999, 2_050, 2_999, 3_000].map(|now| clock.admit(now));
        // Assert
        assert_eq!(admitted, [true, false, true, false, true]);
    }

    #[test]
    fn rewind_and_jump_cannot_replay_consumed_seconds() {
        // Arrange
        let mut clock = DecisionClock::default();
        // Act
        let admitted =
            [5_000, 0, 4_000, 5_999, 100_000, 100_001, 101_000].map(|now| clock.admit(now));
        // Assert
        assert_eq!(admitted, [true, false, false, false, true, false, true]);
    }

    #[test]
    fn maximum_timestamp_does_not_overflow_or_grant_repeated_decisions() {
        // Arrange
        let mut clock = DecisionClock::default();
        // Act
        let admitted = [u64::MAX, u64::MAX, 0].map(|now| clock.admit(now));
        // Assert
        assert_eq!(admitted, [true, false, false]);
    }
}
