//! 挂机 status frames from either transport, buffered as typed screen
//! events for the 活动 hub (stored on the 仙侣助手 任务 page model).
//!
//! `S2cAfkStatus` sits outside `S2cKind` (`decode_s2c` reports it as
//! `Other`); the transports hand it here and the UI system drains it into the
//! shared `core` reducer.

use std::sync::{LazyLock, Mutex};

use xlqy_core::{afk::AfkStatus, assistant::tasks::TaskPageEvent, UiEvent};

static INBOX: LazyLock<Mutex<Vec<UiEvent>>> = LazyLock::new(|| Mutex::new(Vec::new()));

/// Queue a 挂机 status frame. Returns whether `kind` was one (a malformed
/// frame is dropped: it fails closed and changes nothing).
pub(crate) fn receive(kind: u8, frame: &[u8]) -> bool {
    if !xlqy_wire::is_afk_kind(kind) {
        return false;
    }
    queue(xlqy_wire::decode_afk_frame(frame));
    true
}

fn queue(status: Option<AfkStatus>) {
    if let Some(status) = status {
        let event = TaskPageEvent::AfkStatus(Box::new(status));
        INBOX.lock().unwrap().push(UiEvent::AssistantTasks(event));
    }
}

/// The status the open 每日日常 panel still misses (a finished kill task).
pub(crate) fn missing(model: &xlqy_core::UiModel) -> Option<UiEvent> {
    use xlqy_core::daily_panel::{missing_status, DailyEvent};
    if !model.is_open(xlqy_core::WindowId::DailyPanel) {
        return None;
    }
    let world = crate::FBS_WORLD.lock().unwrap();
    let missing = missing_status(model, world.as_ref()?)?;
    Some(UiEvent::DailyPanel(DailyEvent::Sync(missing)))
}

/// A new session: drop queued frames of the previous one.
pub(crate) fn reset() {
    INBOX.lock().unwrap().clear();
}

pub(crate) fn drain() -> Vec<UiEvent> {
    INBOX.lock().unwrap().drain(..).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // One test: the inbox is process-wide, so its steps must not interleave.
    #[test]
    fn only_afk_frames_queue_and_malformed_ones_fail_closed() {
        // Arrange
        reset();
        let afk_kind = xlqy_wire::proto::wrapper::xlqy3::proto::AnyS2c::S2cAfkStatus.0;
        let other_kind = afk_kind.wrapping_add(1);

        // Act
        let other = receive(other_kind, &[]);
        let malformed = receive(afk_kind, &[0, 0, 0, 0]);
        queue(Some(AfkStatus {
            offline_enabled: true,
            ..AfkStatus::default()
        }));
        let events = drain();

        // Assert
        assert!(!other);
        assert!(malformed);
        assert!(matches!(
            events.as_slice(),
            [UiEvent::AssistantTasks(TaskPageEvent::AfkStatus(status))] if status.offline_enabled
        ));
    }
}
