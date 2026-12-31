//! How the workers keep up, as one line in the log every minute.

use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(60);

/// What happened since the last line.
pub(super) struct WorkerReport {
    since: Instant,
    /// How long each job stood in the queue.
    queued: Vec<Duration>,
    pub(super) failed: usize,
    pub(super) late: usize,
    /// The queue was full.
    pub(super) refused: usize,
    /// A client asked for more than it may.
    pub(super) clients_refused: usize,
}

impl Default for WorkerReport {
    fn default() -> Self {
        Self {
            since: Instant::now(),
            queued: Vec::new(),
            failed: 0,
            late: 0,
            refused: 0,
            clients_refused: 0,
        }
    }
}

impl WorkerReport {
    pub(super) fn answered(&mut self, queued: Duration, failed: bool) {
        self.queued.push(queued);
        self.failed += usize::from(failed);
    }

    /// The time within which `percent` of the jobs were started.
    fn started_within(&mut self, percent: usize) -> Duration {
        let Some(last) = self.queued.len().checked_sub(1) else {
            return Duration::ZERO;
        };
        *self.queued.select_nth_unstable(last * percent / 100).1
    }

    /// Called every frame.
    pub(super) fn log_when_due(&mut self) {
        if self.since.elapsed() < EVERY {
            return;
        }
        if self.queued.len() + self.late + self.refused + self.clients_refused > 0 {
            let [half, most, longest] = [50, 99, 100].map(|percent| self.started_within(percent));
            tracing::info!(
                jobs = self.queued.len(),
                ?half,
                ?most,
                ?longest,
                failed = self.failed,
                late = self.late,
                refused = self.refused,
                clients_refused = self.clients_refused,
                "worker jobs of the last minute; how long half, 99% and all of them waited to start"
            );
        }
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_times_are_those_of_the_slowest_jobs() {
        // Arrange
        let mut report = WorkerReport::default();
        for ms in (1..=101).rev() {
            report.answered(Duration::from_millis(ms), false);
        }

        // Act
        let times = [50, 99, 100].map(|percent| report.started_within(percent).as_millis());

        // Assert
        assert_eq!(times, [51, 100, 101]);
    }
}
