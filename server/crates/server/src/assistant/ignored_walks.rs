//! Walks the assistant asked for and the session did not carry out.
//!
//! They are often right to be left out: the character is stunned, or the
//! player walks himself. But a character that stands still because each walk
//! is left out could not be told from one that waits, so each reason gets a
//! line in the log, at most one a minute for each character.
use super::Runtime;

const LINE_EVERY_MS: u64 = 60_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct IgnoredWalks {
    reason: &'static str,
    /// Since the last line.
    times: u32,
    logged_at_ms: u64,
}

impl Runtime {
    /// Counts one walk. When a line is due: how many walks it stands for.
    pub(crate) fn ignored_walk(&mut self, reason: &'static str, now_ms: u64) -> Option<u32> {
        let Some(known) = self
            .ignored_walks
            .iter_mut()
            .find(|known| known.reason == reason)
        else {
            self.ignored_walks.push(IgnoredWalks {
                reason,
                times: 0,
                logged_at_ms: now_ms,
            });
            return Some(1);
        };
        known.times = known.times.saturating_add(1);
        if now_ms.saturating_sub(known.logged_at_ms) < LINE_EVERY_MS {
            return None;
        }
        known.logged_at_ms = now_ms;
        Some(std::mem::take(&mut known.times))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_gets_one_line_a_minute_that_counts_the_walks_since_the_last() {
        // Arrange
        let mut runtime = Runtime::default();

        // Act: one walk a second for two minutes.
        let lines: Vec<_> = (0..=120)
            .filter_map(|second| runtime.ignored_walk("stunned", second * 1_000))
            .collect();

        // Assert
        assert_eq!(lines, [1, 60, 60]);
    }

    #[test]
    fn another_reason_does_not_wait_for_the_first() {
        // Arrange
        let mut runtime = Runtime::default();
        runtime.ignored_walk("stunned", 0);

        // Act
        let line = runtime.ignored_walk("on-sale", 1_000);

        // Assert
        assert_eq!(line, Some(1));
    }
}
