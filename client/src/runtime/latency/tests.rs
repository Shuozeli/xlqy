use std::time::Duration;

use super::probe::PING_INTERVAL;
use super::LatencyProbe;

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

#[test]
fn first_ping_is_due_immediately_on_a_new_connection() {
    // Arrange
    let probe = LatencyProbe::default();

    // Act
    let due = probe.due(ms(0));

    // Assert
    assert_eq!(due, Some(1));
}

#[test]
fn next_ping_waits_for_the_source_interval() {
    // Arrange
    let mut probe = LatencyProbe::default();
    probe.sent(1, ms(1_000));

    // Act
    let early = probe.due(ms(1_000) + PING_INTERVAL - ms(1));
    let on_time = probe.due(ms(1_000) + PING_INTERVAL);

    // Assert
    assert_eq!(early, None);
    assert_eq!(on_time, Some(2));
}

#[test]
fn matching_pong_records_the_monotonic_round_trip() {
    // Arrange
    let mut probe = LatencyProbe::default();
    probe.sent(7, ms(10_000));

    // Act
    let measured = probe.receive(7, ms(10_042));

    // Assert
    assert_eq!(measured, Some(42));
    assert_eq!(probe.latest_ms(), Some(42));
}

#[test]
fn stale_or_mismatched_pongs_are_ignored() {
    // Arrange: ping 1 is replaced by ping 2 before its reply arrives.
    let mut probe = LatencyProbe::default();
    probe.sent(1, ms(0));
    probe.sent(2, PING_INTERVAL);

    // Act
    let stale = probe.receive(1, PING_INTERVAL + ms(5));
    let unknown = probe.receive(99, PING_INTERVAL + ms(6));
    let current = probe.receive(2, PING_INTERVAL + ms(30));
    let duplicate = probe.receive(2, PING_INTERVAL + ms(90));

    // Assert
    assert_eq!((stale, unknown), (None, None));
    assert_eq!(current, Some(30));
    assert_eq!(duplicate, None);
    assert_eq!(probe.latest_ms(), Some(30));
}

#[test]
fn reset_clears_the_value_and_pings_again_at_once() {
    // Arrange
    let mut probe = LatencyProbe::default();
    probe.sent(1, ms(0));
    probe.receive(1, ms(20));

    // Act
    probe.reset();

    // Assert
    assert_eq!(probe.latest_ms(), None);
    assert_eq!(probe.due(ms(21)), Some(2));
    assert_eq!(probe.receive(1, ms(22)), None);
}

#[test]
fn offering_the_ping_on_every_heartbeat_sends_one_per_interval() {
    // Arrange: a hidden tab runs no frames; only the server's 1 s heartbeats
    // offer the ping, over the server's 300 s inbound idle window.
    let mut probe = LatencyProbe::default();
    let mut sent_at = Vec::new();

    // Act
    for second in 0..300 {
        let now = Duration::from_secs(second);
        if let Some(nonce) = probe.due(now) {
            probe.sent(nonce, now);
            sent_at.push(second);
        }
    }

    // Assert: never silent for the 300 s window, and no ping flood.
    assert_eq!(sent_at, [0, 60, 120, 180, 240]);
}
