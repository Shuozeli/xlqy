//! 福利 status frames (`S2cWelfareStatus`) from either transport, buffered as
//! typed screen events for the standalone modern Activity Hub.

use std::sync::{LazyLock, Mutex};

use xlqy_core::{activity_hub::ActivityHubEvent, welfare::WelfareStatus, UiEvent};

static INBOX: LazyLock<Mutex<Vec<UiEvent>>> = LazyLock::new(|| Mutex::new(Vec::new()));

/// Queue a 福利 status frame. Returns whether `kind` was one.
pub(crate) fn receive(kind: u8, frame: &[u8]) -> bool {
    if !xlqy_wire::is_welfare_kind(kind) {
        return false;
    }
    queue(xlqy_wire::decode_welfare_frame(frame));
    true
}

fn queue(status: Option<WelfareStatus>) {
    if let Some(status) = status {
        let event = ActivityHubEvent::WelfareStatus(Box::new(status));
        INBOX.lock().unwrap().push(UiEvent::ActivityHub(event));
    }
}

pub(crate) fn reset() {
    INBOX.lock().unwrap().clear();
}

pub(crate) fn drain() -> Vec<UiEvent> {
    INBOX.lock().unwrap().drain(..).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_welfare_frames_queue_and_malformed_ones_fail_closed() {
        reset();
        let kind = xlqy_wire::proto::wrapper::xlqy3::proto::AnyS2c::S2cWelfareStatus.0;
        let other = kind.wrapping_add(1);

        assert!(!receive(other, &[]));
        assert!(receive(kind, &[0, 0, 0, 0]));
        queue(Some(WelfareStatus {
            points: 60,
            points_cap: 100,
            ..WelfareStatus::default()
        }));

        let events = drain();
        assert!(matches!(
            events.as_slice(),
            [UiEvent::ActivityHub(ActivityHubEvent::WelfareStatus(status))] if status.points == 60
        ));
    }
}
