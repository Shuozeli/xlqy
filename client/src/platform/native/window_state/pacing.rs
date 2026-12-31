//! The frame cap's arithmetic. As in the browser build a capped game draws
//! on every k-th refresh, with k the whole number of refreshes closest to
//! the cap. At k = 1 the swap chain alone sets the pace; above it frames
//! start on an even timer of k refreshes.

use std::time::{Duration, Instant};

/// Without a waiting swap chain (a hidden or covered window) frames may come
/// this many periods early before they are held back.
const BURST: f64 = 2.0;
/// Slightly faster than the display, so a waiting swap chain sets the pace.
const SLACK: f64 = 0.97;

#[derive(Default)]
pub(super) struct Pacer {
    /// When the next frame starts at an even pace.
    due: Option<Instant>,
    period: Duration,
    /// How far before `due` a frame may start, or after it without moving
    /// the timer.
    early: Duration,
    late: Duration,
}

impl Pacer {
    /// How long to hold back a frame that could start at `now`.
    pub(super) fn wait(&mut self, now: Instant, hertz: f64, cap: f64) -> Duration {
        let refresh = 1.0 / hertz.max(1.0);
        let refreshes = (hertz / cap.max(1.0)).round().max(1.0);
        let (period, early, late) = if refreshes >= 2.0 {
            (refreshes * refresh, 0.0, refresh)
        } else {
            (refresh * SLACK, BURST * refresh, 0.0)
        };
        self.period = Duration::from_secs_f64(period);
        self.early = Duration::from_secs_f64(early);
        self.late = Duration::from_secs_f64(late);
        self.due
            .and_then(|due| due.checked_sub(self.early))
            .map_or(Duration::ZERO, |start| start.saturating_duration_since(now))
    }

    pub(super) fn started(&mut self, now: Instant) {
        let from = match self.due {
            Some(due) if now <= due + self.late => due,
            _ => now,
        };
        self.due = Some(from + self.period);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames drawn in one second when each takes `work` and the swap chain
    /// waits for the display (`vsync`) or not.
    fn frames(hertz: f64, cap: f64, work: f64, vsync: bool) -> u32 {
        let origin = Instant::now();
        let at = |seconds: f64| origin + Duration::from_secs_f64(seconds);
        let (mut pacer, mut now, mut count) = (Pacer::default(), 0.0, 0);
        while now < 1.0 {
            now += pacer.wait(at(now), hertz, cap).as_secs_f64();
            pacer.started(at(now));
            now += work;
            if vsync {
                now = ((now * hertz).floor() + 1.0) / hertz + 1e-6;
            }
            count += 1;
        }
        count
    }

    #[test]
    fn a_60_hz_display_is_never_held_back_at_60() {
        // Arrange
        let work = 0.004;

        // Act
        let drawn = frames(60.0, 60.0, work, true);

        // Assert
        assert!((60..=61).contains(&drawn), "{drawn}");
    }

    #[test]
    fn a_cap_draws_on_every_kth_refresh() {
        // Arrange
        let displays = [(60.0, 30.0, 30), (120.0, 60.0, 60), (144.0, 60.0, 72)];

        // Act
        let drawn = displays.map(|(hertz, cap, _)| frames(hertz, cap, 0.003, true));

        // Assert
        for ((hertz, _, expected), drawn) in displays.iter().zip(drawn) {
            assert!(drawn.abs_diff(*expected) <= 1, "{hertz} Hz: {drawn}");
        }
    }

    #[test]
    fn without_a_waiting_swap_chain_the_game_does_not_race() {
        // Arrange
        let work = 0.001;

        // Act
        let drawn = frames(60.0, 60.0, work, false);

        // Assert
        assert!(drawn <= 66, "{drawn}");
    }

    #[test]
    fn a_late_frame_is_not_held_back_further() {
        // Arrange
        let origin = Instant::now();
        let mut pacer = Pacer::default();
        pacer.wait(origin, 120.0, 60.0);
        pacer.started(origin);

        // Act
        let wait = pacer.wait(origin + Duration::from_millis(40), 120.0, 60.0);

        // Assert
        assert_eq!(wait, Duration::ZERO);
    }
}
