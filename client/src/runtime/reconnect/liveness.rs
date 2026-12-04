//! Pure liveness decisions shared by the browser and native transports.
//!
//! "Silent" means no inbound WebSocket message, not no complete frame: the
//! server sends a large frame as messages of at most 32 KiB
//! (`engine_net::liveness::Limits::message_max_bytes` on the server), so a
//! slow link still delivering a 2 MB catalogue is not mistaken for a dead
//! one (2026-11-23: it was, and a remembered login or reconnect below about
//! 190 KB/s retried forever).

use crate::runtime::inbox::ConnStatus;

/// No message for this long shows the stalled standby (the server sends a
/// heartbeat every second).
pub(crate) const STALL_DISPLAY_MS: f64 = 6_000.0;
/// No message for this long on a live link closes it and starts a reconnect.
pub(crate) const STALL_CLOSE_MS: f64 = 12_000.0;
/// A reconnect attempt that has not reached the game after this long is a
/// failed attempt (a stopped server still accepts TCP but never answers).
pub(crate) const RECONNECT_ATTEMPT_MS: f64 = 10_000.0;

/// The connection state the screen shows after `silent_ms` without frames.
pub(crate) fn displayed(status: ConnStatus, silent_ms: f64) -> ConnStatus {
    if status == ConnStatus::Live && silent_ms > STALL_DISPLAY_MS {
        ConnStatus::Lost
    } else {
        status
    }
}

/// Whether an open link must be closed as lost.
pub(crate) fn stalled(status: ConnStatus, silent_ms: f64, reconnecting: bool) -> bool {
    match status {
        ConnStatus::Live => silent_ms > STALL_CLOSE_MS,
        ConnStatus::Connecting => reconnecting && silent_ms > RECONNECT_ATTEMPT_MS,
        ConnStatus::Lost => false,
    }
}
