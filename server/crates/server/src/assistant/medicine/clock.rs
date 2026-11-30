/// Server-hosted equivalent of the original one-second MainLoop callback.
/// Connection initialization establishes the epoch; first callback is one
/// second later. Start/stop/config events must not reset this lifetime clock.
/// Late delivery counts once, not once per skipped second (m_Timer++).
#[derive(Debug, Clone, Default)]
pub(crate) struct MainLoopClock {
    last_callback_ms: Option<u64>,
    counter: u64,
}

impl MainLoopClock {
    pub(crate) fn phase(&self) -> (Option<u64>, u64) {
        (self.last_callback_ms, self.counter)
    }

    pub(crate) fn advance(&mut self, now_ms: u64) -> Option<u64> {
        let Some(last) = self.last_callback_ms else {
            self.last_callback_ms = Some(now_ms);
            return None;
        };
        if now_ms.saturating_sub(last) < 1_000 {
            return None;
        }
        self.last_callback_ms = Some(now_ms);
        self.counter = self.counter.saturating_add(1);
        Some(self.counter)
    }
}

#[cfg(test)]
mod phase_tests {
    use super::*;

    #[test]
    fn observing_mainloop_phase_does_not_initialize_or_advance_it() {
        // Arrange
        let mut clock = MainLoopClock::default();

        // Act
        let uninitialized = clock.phase();
        clock.advance(1_040);
        let initialized = clock.phase();
        clock.advance(2_040);
        let completed = clock.phase();

        // Assert
        assert_eq!(uninitialized, (None, 0));
        assert_eq!(initialized, (Some(1_040), 0));
        assert_eq!(completed, (Some(2_040), 1));
        assert_eq!(clock.phase(), completed);
    }
}
