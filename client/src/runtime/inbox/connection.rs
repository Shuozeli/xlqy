//! Connection lifecycle state published by the platform transport.

#[cfg(target_arch = "wasm32")]
use std::sync::{LazyLock, Mutex};

/// Explicit connection state — driven by the WebSocket lifecycle, NOT inferred
/// from whether world data happens to exist. `Live` requires an actual world
/// snapshot and fresh inbound traffic. The server's effect tick may push typed
/// deltas, but the always-periodic frame is heartbeat-only; it must not carry
/// position/UI/gameplay domains.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ConnStatus {
    Connecting,
    Live,
    Lost,
}
/// `(status, last_frame_ms)` — `last_frame_ms` is the JS epoch ms of the most
/// recent inbound frame (the heartbeat clock).
#[cfg(target_arch = "wasm32")]
pub(crate) static CONN: LazyLock<Mutex<(ConnStatus, f64)>> =
    LazyLock::new(|| Mutex::new((ConnStatus::Connecting, 0.0)));
