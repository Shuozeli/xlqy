//! Live XLQY 3.0 `S2cV3State` frame inbox (binary FlatBuffers, zero JSON).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use xlqy_core::v3_ui::V3LiveState;

static LIVE_STATE: LazyLock<Mutex<Option<V3LiveState>>> = LazyLock::new(|| Mutex::new(None));
static STATE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Decode and store an incoming `S2cV3State` binary FlatBuffers frame.
pub(crate) fn receive(kind: u8, frame: &[u8]) -> bool {
    if !xlqy_wire::is_v3_kind(kind) {
        return false;
    }
    if let Some(mut state) = xlqy_wire::decode_v3_frame(frame) {
        state.state_seq = STATE_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
        *LIVE_STATE.lock().unwrap() = Some(state);
    }
    true
}

/// Read the latest authoritative `V3LiveState` received from the server.
pub(crate) fn latest() -> Option<V3LiveState> {
    LIVE_STATE.lock().unwrap().clone()
}

/// The number of the latest state; a new one means there is something to read.
#[cfg(feature = "godot_host")]
pub(crate) fn seq() -> u64 {
    STATE_SEQ.load(Ordering::Relaxed)
}

/// Look at the latest state without copying it.
#[cfg(feature = "godot_host")]
pub(crate) fn with_latest<T>(look: impl FnOnce(Option<&V3LiveState>) -> T) -> T {
    look(LIVE_STATE.lock().unwrap().as_ref())
}

/// Clear cached state when switching sessions.
pub(crate) fn reset() {
    *LIVE_STATE.lock().unwrap() = None;
    STATE_SEQ.fetch_add(1, Ordering::Relaxed);
}

#[cfg(test)]
static TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
pub(crate) fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
pub(crate) fn set_for_test(mut state: V3LiveState) {
    state.state_seq = STATE_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
    *LIVE_STATE.lock().unwrap() = Some(state);
}
