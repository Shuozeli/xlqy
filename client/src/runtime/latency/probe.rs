//! Pure ping bookkeeping: nonce correlation and round-trip measurement.

use std::time::Duration;

/// GameMain.cpp sends NM_PING every 1500 ticks (60 s at 25 fps).
pub(crate) const PING_INTERVAL: Duration = Duration::from_secs(60);

#[derive(Debug, Default)]
pub(crate) struct LatencyProbe {
    last_nonce: u32,
    /// The single outstanding ping: nonce and monotonic send time.
    pending: Option<(u32, Duration)>,
    /// `None` until the first ping of a connection is sent: due immediately.
    next_due: Option<Duration>,
    latest_ms: Option<u32>,
}

impl LatencyProbe {
    /// The nonce to send now, if a ping is due. Nonces never repeat within a
    /// process run (wrapping only after 2^32 pings) and are never zero.
    pub(crate) fn due(&self, now: Duration) -> Option<u32> {
        self.next_due
            .is_none_or(|due| now >= due)
            .then(|| self.last_nonce.wrapping_add(1).max(1))
    }

    /// Record a ping the transport accepted. A still-outstanding older ping
    /// becomes stale: its late reply no longer matches.
    pub(crate) fn sent(&mut self, nonce: u32, now: Duration) {
        self.last_nonce = nonce;
        self.pending = Some((nonce, now));
        self.next_due = Some(now + PING_INTERVAL);
    }

    /// Apply a reply. Returns the measured milliseconds, or `None` for a
    /// stale, duplicated, or mismatched nonce, which is ignored.
    pub(crate) fn receive(&mut self, nonce: u32, now: Duration) -> Option<u32> {
        let (expected, sent_at) = self.pending?;
        if nonce != expected {
            return None;
        }
        self.pending = None;
        let elapsed = now.saturating_sub(sent_at).as_millis();
        let ms = u32::try_from(elapsed).unwrap_or(u32::MAX);
        self.latest_ms = Some(ms);
        Some(ms)
    }

    pub(crate) fn reset(&mut self) {
        self.pending = None;
        self.next_due = None;
        self.latest_ms = None;
    }

    pub(crate) fn latest_ms(&self) -> Option<u32> {
        self.latest_ms
    }
}
