//! Server time on the client's render timeline: the heartbeat anchor that
//! motion plans and server-time deadlines are mapped through.

/// Maps server timestamps onto the client's controlled render timeline without
/// mixing wall-clock and logical-clock domains.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServerTimelineAnchor {
    server_time_ms: Option<u64>,
    /// Latest local observation of this server timestamp. Server-time decisions
    /// must continue to follow repeated heartbeats while simulation is paused.
    local_time_ms: u64,
    /// First local observation of this server timestamp. Repeated heartbeats
    /// must not shift the start of an already-authoritative motion plan.
    motion_local_time_ms: u64,
}

impl ServerTimelineAnchor {
    pub fn observe(&mut self, server_time_ms: u64, local_time_ms: u64) {
        if self
            .server_time_ms
            .is_none_or(|current| server_time_ms >= current)
        {
            if self.server_time_ms != Some(server_time_ms) {
                self.motion_local_time_ms = match self.server_time_ms {
                    Some(previous) => smoothed_motion_anchor(
                        self.motion_local_time_ms
                            .saturating_add(server_time_ms - previous),
                        local_time_ms,
                    ),
                    None => local_time_ms,
                };
            }
            self.server_time_ms = Some(server_time_ms);
            self.local_time_ms = local_time_ms;
        }
    }

    pub fn local_time_for(&self, server_time_ms: u64, fallback_local_ms: u64) -> u64 {
        let Some(anchor_server_ms) = self.server_time_ms else {
            return fallback_local_ms;
        };
        if server_time_ms <= anchor_server_ms {
            self.motion_local_time_ms
                .saturating_sub(anchor_server_ms - server_time_ms)
        } else {
            self.motion_local_time_ms
                .saturating_add(server_time_ms - anchor_server_ms)
        }
    }

    /// Estimate the current authoritative server timestamp on the client
    /// render timeline. Until the first heartbeat establishes an anchor, no
    /// server-time decision can be made safely.
    pub fn server_time_for(&self, local_time_ms: u64) -> Option<u64> {
        self.server_time_ms.map(|anchor_server_ms| {
            if local_time_ms <= self.local_time_ms {
                anchor_server_ms.saturating_sub(self.local_time_ms - local_time_ms)
            } else {
                anchor_server_ms.saturating_add(local_time_ms - self.local_time_ms)
            }
        })
    }
}

/// A heartbeat later than the steady anchor by more than this is a real
/// clock change (a stall, a reconnect, a controlled render clock) and moves
/// the anchor at once.
const ANCHOR_RESYNC_MS: u64 = 250;
/// Otherwise a late heartbeat pulls the anchor 1/8 of the way: network
/// jitter no longer moves every motion plan's start, so remote actors do
/// not jump back and forth by `speed × jitter`.
const ANCHOR_FOLLOW_DIVISOR: u64 = 8;

/// The local instant a new server timestamp maps to. `predicted` carries the
/// previous anchor forward by the server time that passed; `arrived` is when
/// this heartbeat was observed (always a little late: network and frame).
/// The earliest arrival is the best estimate, so an earlier one is taken as
/// is; a later one is followed slowly, or at once past `ANCHOR_RESYNC_MS`.
fn smoothed_motion_anchor(predicted: u64, arrived: u64) -> u64 {
    if arrived <= predicted {
        return arrived;
    }
    let late = arrived - predicted;
    if late > ANCHOR_RESYNC_MS {
        return arrived;
    }
    predicted + late / ANCHOR_FOLLOW_DIVISOR
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heartbeat_anchor_replays_a_plan_from_its_server_start_time() {
        let mut anchor = ServerTimelineAnchor::default();
        assert_eq!(anchor.server_time_for(2_000), None);
        anchor.observe(10_000, 2_000);
        assert_eq!(anchor.local_time_for(9_500, 2_100), 1_500);
        assert_eq!(anchor.local_time_for(10_250, 2_100), 2_250);
        assert_eq!(anchor.server_time_for(2_250), Some(10_250));
        assert_eq!(anchor.server_time_for(1_500), Some(9_500));
    }

    #[test]
    fn a_heartbeat_delayed_by_jitter_barely_moves_the_motion_anchor() {
        // Arrange: one on-time heartbeat, then one 40 ms late.
        let mut anchor = ServerTimelineAnchor::default();
        anchor.observe(10_000, 2_000);

        // Act
        anchor.observe(11_000, 3_040);

        // Assert: plans keep their start within 5 ms of the steady clock.
        assert_eq!(anchor.local_time_for(11_000, 3_040), 3_005);
    }

    #[test]
    fn an_earlier_heartbeat_or_a_long_stall_reanchors_at_once() {
        // Arrange
        let mut early = ServerTimelineAnchor::default();
        early.observe(10_000, 2_050);
        let mut stalled = ServerTimelineAnchor::default();
        stalled.observe(10_000, 2_000);

        // Act: a faster delivery, and a 1 s local stall.
        early.observe(11_000, 3_010);
        stalled.observe(11_000, 4_000);

        // Assert
        assert_eq!(early.local_time_for(11_000, 3_010), 3_010);
        assert_eq!(stalled.local_time_for(11_000, 4_000), 4_000);
    }

    #[test]
    fn duplicate_server_heartbeat_does_not_reanchor_local_motion_time() {
        // Arrange: the render clock has advanced 1 second while the paused
        // server still emits heartbeats with its previous timestamp.
        let mut anchor = ServerTimelineAnchor::default();
        anchor.observe(1_120, 8_376);

        // Act: a duplicate heartbeat arrives before the server catches up.
        anchor.observe(1_120, 9_376);

        // Assert: when the server advances and starts a plan, both clocks map
        // that plan to the same logical instant instead of delaying it 1 second.
        assert_eq!(anchor.local_time_for(2_120, 9_376), 9_376);
    }

    #[test]
    fn duplicate_server_heartbeat_still_reanchors_server_time_for_expiry() {
        // Arrange: the server clock is paused while the client clock advances.
        let mut anchor = ServerTimelineAnchor::default();
        anchor.observe(1_120, 8_376);

        // Act: another heartbeat reports the same server time one local second later.
        anchor.observe(1_120, 9_376);

        // Assert: guild deadlines use the latest heartbeat, not the motion anchor.
        assert_eq!(anchor.server_time_for(9_576), Some(1_320));
    }
}
