//! Answers to a 问题反馈 (`S2cFeedbackResult`), kept as typed screen events
//! until the UI system drains them (like 邮箱 frames).

use std::sync::Mutex;

use xlqy_core::{feedback::FeedbackEvent, UiEvent};

static INBOX: Mutex<Vec<UiEvent>> = Mutex::new(Vec::new());

/// Queue an answer. Returns whether `kind` was one; a malformed one is dropped.
pub(crate) fn receive(kind: u8, frame: &[u8]) -> bool {
    if !xlqy_wire::is_feedback_kind(kind) {
        return false;
    }
    if let Some(answer) = xlqy_wire::decode_feedback_frame(frame) {
        INBOX.lock().unwrap().push(UiEvent::Feedback(FeedbackEvent::Answer(answer)));
    }
    true
}

/// A new session: the previous one does not answer any more.
pub(crate) fn reset() {
    let mut inbox = INBOX.lock().unwrap();
    inbox.clear();
    inbox.push(UiEvent::Feedback(FeedbackEvent::Reset));
}

pub(crate) fn drain() -> Vec<UiEvent> {
    INBOX.lock().unwrap().drain(..).collect()
}
