//! Inbox for server-pushed `S2cDiagnosticLogRequest` frames (3.0.8).

use std::sync::Mutex;
use xlqy_wire::DiagLogRequest;

static PENDING: Mutex<Vec<DiagLogRequest>> = Mutex::new(Vec::new());

pub(crate) fn receive(kind: u8, frame: &[u8]) -> bool {
    if !xlqy_wire::is_diag_log_kind(kind) {
        return false;
    }
    if let Some(req) = xlqy_wire::decode_diag_log_frame(frame) {
        let mut queue = PENDING.lock().unwrap();
        if queue.len() < 8 {
            queue.push(req);
        }
    }
    true
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn take_pending() -> Vec<DiagLogRequest> {
    std::mem::take(&mut *PENDING.lock().unwrap())
}

pub(crate) fn reset() {
    PENDING.lock().unwrap().clear();
}
