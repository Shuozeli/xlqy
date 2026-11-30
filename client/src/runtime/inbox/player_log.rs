//! 日志 frames from either transport, buffered as typed screen events.
//!
//! `S2cPlayerLogPage` / `S2cPlayerLogAppend` sit outside `S2cKind`
//! (`decode_s2c` reports them as `Other`); the transports hand those frames
//! here and the UI system drains them into the shared `core` reducer.

use std::sync::{LazyLock, Mutex};

use xlqy_core::{player_log::PlayerLogEvent, UiEvent};
use xlqy_wire::player_log::LogFrame;

static INBOX: LazyLock<Mutex<Vec<UiEvent>>> = LazyLock::new(|| Mutex::new(Vec::new()));

/// Queue a 日志 frame. Returns whether `kind` was a 日志 frame (a malformed
/// one is dropped: it fails closed and changes nothing).
pub(crate) fn receive(kind: u8, frame: &[u8]) -> bool {
    if !xlqy_wire::is_player_log_kind(kind) {
        return false;
    }
    queue(xlqy_wire::decode_player_log_frame(frame));
    true
}

fn queue(frame: Option<LogFrame>) {
    let event = match frame {
        Some(LogFrame::Page(page)) => PlayerLogEvent::Page(page),
        Some(LogFrame::Append(entries)) => PlayerLogEvent::Append(entries),
        None => return,
    };
    INBOX.lock().unwrap().push(UiEvent::PlayerLog(event));
}

/// A new session: drop queued frames of the previous one and forget its log.
pub(crate) fn reset() {
    let mut inbox = INBOX.lock().unwrap();
    inbox.clear();
    inbox.push(UiEvent::PlayerLog(PlayerLogEvent::Reset));
}

pub(crate) fn drain() -> Vec<UiEvent> {
    INBOX.lock().unwrap().drain(..).collect()
}

#[cfg(test)]
pub(crate) fn queue_for_test(frame: Option<LogFrame>) {
    queue(frame);
}
