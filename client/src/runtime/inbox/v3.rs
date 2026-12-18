//! Live XLQY 3.0 `S2cV3State` frame inbox (binary FlatBuffers, zero JSON).

use std::sync::{LazyLock, Mutex};

use xlqy_core::v3_ui::V3LiveState;

static LIVE_STATE: LazyLock<Mutex<Option<V3LiveState>>> = LazyLock::new(|| Mutex::new(None));

/// Decode and store an incoming `S2cV3State` binary FlatBuffers frame.
pub(crate) fn receive(kind: u8, frame: &[u8]) -> bool {
    if !xlqy_wire::is_v3_kind(kind) {
        return false;
    }
    if let Some(state) = xlqy_wire::decode_v3_frame(frame) {
        *LIVE_STATE.lock().unwrap() = Some(state);
    }
    true
}

/// Read the latest authoritative `V3LiveState` received from the server.
pub(crate) fn latest() -> Option<V3LiveState> {
    LIVE_STATE.lock().unwrap().clone()
}

/// Clear cached state when switching sessions.
pub(crate) fn reset() {
    *LIVE_STATE.lock().unwrap() = None;
}

#[cfg(test)]
pub(crate) fn set_for_test(state: V3LiveState) {
    *LIVE_STATE.lock().unwrap() = Some(state);
}
