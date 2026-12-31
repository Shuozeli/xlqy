//! The clicks that wait for the server, for the notice at the place of the
//! click (`xlqy_app::AnswerWatch` has the rules). Both clients send every
//! command of a window through [`sent`].

use std::sync::Mutex;

use xlqy_app::{AnswerWatch, ClientCommand, WaitNote};

use super::monotonic_now;

static WATCH: Mutex<AnswerWatch> = Mutex::new(AnswerWatch::new());

fn now_ms() -> u64 {
    u64::try_from(monotonic_now().as_millis()).unwrap_or(u64::MAX)
}

/// `command` went out: send the ping that comes back once it is done.
pub(crate) fn sent(command: &ClientCommand, try_send: fn(&[u8]) -> Result<(), &'static str>) {
    let Some(doing) = xlqy_app::waiting::doing(command) else {
        return;
    };
    let mut watch = WATCH.lock().unwrap();
    if !crate::runtime::send_gate::in_world() {
        // Nothing goes out now.
        watch.forget();
        return;
    }
    if let Some(nonce) = watch.sent(doing, now_ms()) {
        if try_send(&xlqy_wire::encode_ping(nonce)).is_err() {
            watch.forget();
        }
    }
}

pub(super) fn receive_pong(nonce: u32) {
    WATCH.lock().unwrap().answered(nonce);
}

/// The notice to show now.
pub(crate) fn note() -> Option<WaitNote> {
    let mut watch = WATCH.lock().unwrap();
    if !crate::runtime::send_gate::in_world() {
        // The link is gone; the reconnect has a message of its own.
        watch.forget();
    }
    watch.note(now_ms())
}
