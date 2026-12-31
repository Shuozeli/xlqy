//! No timer of a session may take the game thread for itself.
//!
//! A step that is taken back puts back what started it. When that is a timer
//! which has run out, it fires again at once, and so on without end: every
//! player waits, and nothing is written about why. So a timer that fires
//! again and again for the same moment is stopped here, whatever its step
//! has answered.

use std::time::Instant;

/// So often a timer may fire for the same moment. A step deals at once with
/// all that is due, so once is enough; the rest is patience.
const LIMIT: u32 = 50;

/// How often each timer of a session has fired for the same moment.
#[derive(Default)]
pub(crate) struct IdleTimers([Option<(Instant, u32)>; 4]);

impl IdleTimers {
    /// The timer `index` fires for the moment `at`. True when it has done so
    /// too often. Timers that set their next moment first are not counted.
    pub(crate) fn fired(&mut self, index: usize, at: Option<Instant>) -> bool {
        let (Some(at), Some(before)) = (at, self.0.get_mut(index)) else {
            return false;
        };
        let times = match before {
            Some((moment, times)) if *moment == at => *times + 1,
            _ => 1,
        };
        *before = Some((at, times));
        times > LIMIT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_timer_that_fires_for_one_moment_only_is_stopped() {
        // Arrange
        let mut timers = IdleTimers::default();
        let at = Instant::now();

        // Act
        let fires = (1..1000).find(|_| timers.fired(3, Some(at)));

        // Assert
        assert_eq!(fires, Some(LIMIT + 1));
    }

    #[test]
    fn a_timer_that_goes_on_is_never_stopped() {
        // Arrange
        let mut timers = IdleTimers::default();
        let start = Instant::now();

        // Act
        let stopped = (0..1000).any(|turn| {
            timers.fired(0, Some(start + Duration::from_millis(turn)))
                || timers.fired(3, Some(start + Duration::from_millis(turn / 10)))
        });

        // Assert
        assert!(!stopped);
    }
}
