//! 日志 frames reach the screen event queue once, in order; a new session
//! drops the previous one's queued frames.

use super::player_log::*;
use xlqy_core::{
    player_log::{LogEntry, LogPage, PlayerLogEvent},
    UiEvent,
};
use xlqy_wire::player_log::LogFrame;

fn kinds(events: &[UiEvent]) -> Vec<&'static str> {
    events
        .iter()
        .map(|event| match event {
            UiEvent::PlayerLog(PlayerLogEvent::Page(_)) => "page",
            UiEvent::PlayerLog(PlayerLogEvent::Append(_)) => "append",
            UiEvent::PlayerLog(PlayerLogEvent::Reset) => "reset",
            _ => "other",
        })
        .collect()
}

// One test: the inbox is process-wide, so its steps must not interleave.
#[test]
fn frames_queue_in_order_malformed_ones_fail_closed_and_reset_clears() {
    // Arrange
    drain();
    let page_kind = xlqy_wire::proto::wrapper::xlqy3::proto::AnyS2c::S2cPlayerLogPage.0;
    let entry = LogEntry {
        seq: 3,
        ..LogEntry::default()
    };

    // Act
    let other = receive(page_kind.wrapping_add(100), b"not a log frame");
    let malformed = receive(page_kind, b"\x04\x00\x00\x00junk");
    queue_for_test(Some(LogFrame::Page(LogPage::default())));
    queue_for_test(Some(LogFrame::Append(vec![entry])));
    let queued = drain();
    queue_for_test(Some(LogFrame::Append(Vec::new())));
    reset();
    let after_reset = drain();

    // Assert
    assert!(!other);
    assert!(malformed, "a 日志 kind is claimed even when malformed");
    assert_eq!(kinds(&queued), ["page", "append"]);
    assert_eq!(kinds(&after_reset), ["reset"]);
}
