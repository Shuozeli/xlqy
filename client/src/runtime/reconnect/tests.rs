use super::liveness::*;
use super::take_due;
use crate::runtime::inbox::ConnStatus;
use std::time::Duration;

#[test]
fn a_live_link_silent_for_seven_seconds_shows_the_stalled_standby() {
    // Arrange
    let silent_ms = 7_000.0;

    // Act
    let shown = displayed(ConnStatus::Live, silent_ms);

    // Assert
    assert_eq!(shown, ConnStatus::Lost);
}

#[test]
fn a_live_link_with_fresh_frames_stays_live() {
    // Arrange
    let silent_ms = 900.0;

    // Act
    let shown = displayed(ConnStatus::Live, silent_ms);

    // Assert
    assert_eq!(shown, ConnStatus::Live);
}

#[test]
fn a_live_link_is_closed_only_after_twelve_silent_seconds() {
    // Arrange
    let samples = [6_500.0, 12_000.0, 12_001.0];

    // Act
    let closed = samples.map(|silent_ms| stalled(ConnStatus::Live, silent_ms, false));

    // Assert
    assert_eq!(closed, [false, false, true]);
}

#[test]
fn a_slow_handshake_fails_only_a_reconnect_attempt() {
    // Arrange
    let silent_ms = RECONNECT_ATTEMPT_MS + 1.0;

    // Act
    let reconnect = stalled(ConnStatus::Connecting, silent_ms, true);
    let manual_lobby = stalled(ConnStatus::Connecting, silent_ms, false);

    // Assert
    assert!(reconnect);
    assert!(!manual_lobby);
}

#[test]
fn a_closed_link_is_never_closed_again() {
    // Arrange
    let silent_ms = 60_000.0;

    // Act
    let closed = stalled(ConnStatus::Lost, silent_ms, true);

    // Assert
    assert!(!closed);
}

#[test]
fn the_backoff_fires_once_when_its_deadline_passes() {
    // Arrange
    let mut due = Some(Duration::from_secs(5));

    // Act
    let early = take_due(&mut due, Duration::from_secs(4));
    let on_time = take_due(&mut due, Duration::from_secs(5));
    let again = take_due(&mut due, Duration::from_secs(6));

    // Assert
    assert_eq!([early, on_time, again], [false, true, false]);
}

/// The largest WebSocket message the server sends (`Limits::message_max_bytes`).
const SERVER_MESSAGE_MAX_BYTES: f64 = 32.0 * 1024.0;

/// Milliseconds a link of `bytes_per_second` takes to deliver `bytes`.
fn transfer_ms(bytes: f64, bytes_per_second: f64) -> f64 {
    bytes / bytes_per_second * 1000.0
}

#[test]
fn a_whole_catalogue_frame_on_a_slow_link_outlasts_the_reconnect_attempt() {
    // Arrange: the 1.88 MB catalogue at 120 KB/s, measured 2026-11-23 as a
    // 23 s gap when the server sent it as one WebSocket message.
    let silent_ms = transfer_ms(1_882_780.0, 120.0 * 1024.0);

    // Act
    let closed = stalled(ConnStatus::Connecting, silent_ms, true);

    // Assert: why frames must be split; beating per frame loops forever.
    assert!(closed);
}

#[test]
fn split_messages_keep_a_slow_reconnect_attempt_and_live_link_open() {
    // Arrange: one server message at the slowest link the server keeps
    // (32 KiB/s) and at a congested 120 KB/s China-Tokyo link.
    let gaps = [32.0 * 1024.0, 120.0 * 1024.0].map(|rate| transfer_ms(SERVER_MESSAGE_MAX_BYTES, rate));

    // Act
    let outcomes = gaps.map(|gap| {
        (
            stalled(ConnStatus::Connecting, gap, true),
            stalled(ConnStatus::Live, gap, false),
            displayed(ConnStatus::Live, gap),
        )
    });

    // Assert
    assert_eq!(outcomes, [(false, false, ConnStatus::Live); 2]);
}
