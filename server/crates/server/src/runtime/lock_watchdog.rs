//! Reports a world lock that stays held, the symptom of a session stalling
//! every other session (heartbeats stop and clients see a frozen game).

use std::time::Duration;

use crate::world::SharedWorld;

/// A world lock unavailable for this long is reported.
pub(super) const HELD_REPORT_AFTER: Duration = Duration::from_secs(2);
const SAMPLE_EVERY: Duration = Duration::from_millis(250);

/// Tracks one continuous stretch of failed lock probes.
#[derive(Debug, Default)]
pub(super) struct HeldLock {
    since: Option<Duration>,
    reported: bool,
}

impl HeldLock {
    /// Feeds one probe at `now`; returns how long the lock has been held the
    /// first time a stretch passes the report threshold.
    pub(super) fn observe(&mut self, now: Duration, available: bool) -> Option<Duration> {
        self.observe_after(now, available, HELD_REPORT_AFTER)
    }

    /// [`HeldLock::observe`] with its own report threshold.
    fn observe_after(
        &mut self,
        now: Duration,
        available: bool,
        report_after: Duration,
    ) -> Option<Duration> {
        if available {
            *self = Self::default();
            return None;
        }
        let since = *self.since.get_or_insert(now);
        let held = now.saturating_sub(since);
        if self.reported || held < report_after {
            return None;
        }
        self.reported = true;
        Some(held)
    }

    /// The stretch that just ended, when it had been reported.
    fn reported_since(&self) -> Option<Duration> {
        self.reported.then_some(self.since).flatten()
    }
}

/// The source-script gate legitimately stays held across a teammate
/// prepare (up to 5 s per teammate); far longer means a stuck holder, the
/// 2026-11-23 symptom (see `script_gate`).
const SCRIPT_GATE_REPORT_AFTER: Duration = Duration::from_secs(30);

/// Samples the world lock until the task is aborted.
pub(super) async fn run(world: SharedWorld) {
    let start = tokio::time::Instant::now();
    let mut held = HeldLock::default();
    let mut gate_held = HeldLock::default();
    let mut interval = tokio::time::interval(SAMPLE_EVERY);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;
        let now = start.elapsed();
        let available = world.try_lease().is_some();
        if available {
            if let Some(since) = held.reported_since() {
                tracing::warn!(
                    held_ms = now.saturating_sub(since).as_millis() as u64,
                    "world lock released after a long hold"
                );
            }
        }
        if let Some(duration) = held.observe(now, available) {
            tracing::warn!(
                held_ms = duration.as_millis() as u64,
                "world lock held for more than {} s; sessions are stalled",
                HELD_REPORT_AFTER.as_secs()
            );
        }
        // While the world is leased the gate cannot be read; it counts as
        // held only when it is seen held.
        let gate_free = crate::script_gate::is_held(&world) != Some(true);
        if let Some(duration) = gate_held.observe_after(now, gate_free, SCRIPT_GATE_REPORT_AFTER) {
            tracing::error!(
                held_ms = duration.as_millis() as u64,
                "source-script gate held for more than {} s; scripted kills and task scripts are stalled",
                SCRIPT_GATE_REPORT_AFTER.as_secs()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lock_held_past_two_seconds_is_reported_once() {
        // Arrange
        let mut held = HeldLock::default();
        let probes = [0, 1_000, 2_000, 2_250, 2_500].map(Duration::from_millis);

        // Act
        let reports = probes.map(|now| held.observe(now, false));

        // Assert
        assert_eq!(
            reports,
            [None, None, Some(Duration::from_secs(2)), None, None]
        );
    }

    #[test]
    fn a_released_lock_starts_a_new_stretch() {
        // Arrange
        let mut held = HeldLock::default();
        held.observe(Duration::ZERO, false);
        held.observe(Duration::from_millis(1_900), true);

        // Act
        let report = held.observe(Duration::from_millis(3_000), false);

        // Assert
        assert_eq!(report, None);
    }

    #[tokio::test]
    async fn a_free_world_lock_is_available_to_the_probe() {
        // Arrange
        let world = crate::world::World::new(
            Default::default(),
            Default::default(),
            crate::passability::PassabilityMap::new(),
            Default::default(),
        );
        let world: SharedWorld = crate::world::share(world);
        let guard = world.lease().await;

        // Act
        let while_held = world.try_lease().is_some();
        drop(guard);
        let after = world.try_lease().is_some();

        // Assert
        assert_eq!((while_held, after), (false, true));
    }
}
