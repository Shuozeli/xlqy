//! Network latency probe (Menu.cpp 网速, GameMain.cpp NM_PING).
//!
//! The original sends NM_PING when the connection opens and then every 1500
//! ticks (60 s at 25 fps), storing the elapsed milliseconds when the reply
//! arrives. Both transports share this module: `ws_send` offers the due ping
//! to the platform's `try_send_bytes`, and each platform's receive path hands
//! `S2cPong` nonces to [`receive_pong`]. Time is `bevy::platform::time::Instant`
//! (std `Instant` natively, `performance.now()` on WASM), never wall clock.

pub(crate) mod answers;
mod probe;
#[cfg(test)]
mod tests;

use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use bevy::platform::time::Instant;
pub(crate) use probe::LatencyProbe;

static PROBE: LazyLock<Mutex<LatencyProbe>> = LazyLock::new(Default::default);
static EPOCH: LazyLock<Instant> = LazyLock::new(Instant::now);

fn monotonic_now() -> Duration {
    EPOCH.elapsed()
}

/// Send the ping when one is due. A transport that is not open yet refuses
/// the frame, so the first ping goes out as soon as the session can carry it.
pub(crate) fn send_due_ping(try_send: fn(&[u8]) -> Result<(), &'static str>) {
    let now = monotonic_now();
    let mut probe = PROBE.lock().unwrap();
    let Some(nonce) = probe.due(now) else {
        return;
    };
    if try_send(&xlqy_wire::encode_ping(nonce)).is_ok() {
        probe.sent(nonce, now);
    }
}

/// A 1 s server heartbeat arrived. A hidden browser tab gets no
/// requestAnimationFrame, so the Bevy frame that offers the 60 s NM_PING
/// stops and the server closes the link after 300 s of silence; socket
/// message events still fire there, so the web transport also offers the due
/// ping here and an open, unattended page stays online like the source client.
#[cfg(target_arch = "wasm32")]
pub(crate) fn heartbeat_received(
    server_time_ms: u64,
    try_send: fn(&[u8]) -> Result<(), &'static str>,
) {
    super::inbox::SERVER_TIME_INBOX
        .lock()
        .unwrap()
        .push(server_time_ms);
    send_due_ping(try_send);
}

pub(crate) fn receive_pong(nonce: u32) {
    PROBE.lock().unwrap().receive(nonce, monotonic_now());
    answers::receive_pong(nonce);
}

/// A new or closed connection: forget the outstanding ping and the old value,
/// and ping again as soon as the next session opens.
pub(crate) fn reset() {
    PROBE.lock().unwrap().reset();
}

/// The latest measured round trip, if any reply arrived on this connection.
pub(crate) fn latest_ms() -> Option<u32> {
    PROBE.lock().unwrap().latest_ms()
}
