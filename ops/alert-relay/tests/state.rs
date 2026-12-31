mod support;

use support::*;
use xlqy_alert_relay::state::{Metric, State};

const TIMER: &str = " WARN xlqy3_server::ws: [ws] source Sleep timer: selected revive command requires a dead player";
const SAVE: &str = "ERROR xlqy3_server::saver: SAVING FAILED; the server stops and storage stays at the last good save";

/// The numbers that say how the game or its host is doing now.
fn numbers_of_now(metrics: &[Metric]) -> Vec<&'static str> {
    let about_the_relay = ["xlqy_relay_heartbeat_timestamp_seconds", "xlqy_host_connected", "xlqy_last_read_timestamp_seconds"];
    let now = metrics.iter().filter(|metric| !metric.counter && !about_the_relay.contains(&metric.name));
    now.filter(|metric| metric.points.iter().any(|point| point.value.is_some())).map(|metric| metric.name).collect()
}

fn running() -> State {
    let mut state = State::default();
    feed(&mut state, &[probe(T0, 41), stats(T0 + 1, 41, 1500, 4), workers(T0 + 1, 41)], T0 + 1);
    state
}

#[test]
fn a_running_server_has_all_its_numbers() {
    // Arrange
    let state = running();

    // Act
    let metrics = state.metrics(relay(T0 + 2));

    // Assert
    assert_eq!(value(&metrics, "xlqy_frames_per_minute"), Some(1500.0));
    assert_eq!(value(&metrics, "xlqy_online_players"), Some(4.0));
    assert_eq!(value(&metrics, "xlqy_service_up"), Some(1.0));
    assert_eq!(value(&metrics, "xlqy_save_age_seconds"), Some(8.0));
    assert_eq!(value_of(&metrics, "xlqy_worker_wait_seconds", &[("share", "all")]), Some(2.0));
    assert_eq!(value(&metrics, "xlqy_last_read_timestamp_seconds"), Some(relay(T0 + 1)));
}

#[test]
fn nothing_old_is_left_after_the_host_is_lost() {
    // Arrange
    let mut state = running();

    // Act
    state.lost();

    // Assert
    let metrics = state.metrics(relay(T0 + 2));
    assert_eq!(numbers_of_now(&metrics), Vec::<&str>::new());
    assert_eq!(value(&metrics, "xlqy_host_connected"), Some(0.0));
    assert_eq!(value(&metrics, "xlqy_last_read_timestamp_seconds"), Some(relay(T0 + 1)));
}

#[test]
fn a_silent_host_counts_as_lost_even_if_the_connection_stands() {
    // Arrange
    let state = running();

    // Act
    let metrics = state.metrics(relay(T0 + 90));

    // Assert
    assert_eq!(numbers_of_now(&metrics), Vec::<&str>::new());
    assert_eq!(value(&metrics, "xlqy_host_connected"), Some(0.0));
}

#[test]
fn a_minute_line_is_not_repeated_when_the_next_ones_do_not_come() {
    // Arrange
    let mut state = running();
    feed(&mut state, &[probe(T0 + 200, 41)], T0 + 200);

    // Act
    let metrics = state.metrics(relay(T0 + 200));

    // Assert
    assert_eq!(value(&metrics, "xlqy_frames_per_minute"), None);
    assert_eq!(value(&metrics, "xlqy_service_up"), Some(1.0));
}

#[test]
fn a_server_that_is_down_has_no_game_numbers() {
    // Arrange
    let mut state = running();

    // Act
    feed(&mut state, &[probe_down(T0 + 30)], T0 + 30);

    // Assert
    let metrics = state.metrics(relay(T0 + 30));
    assert_eq!(value(&metrics, "xlqy_service_up"), Some(0.0));
    assert_eq!(value(&metrics, "xlqy_online_players"), None);
    assert_eq!(value(&metrics, "xlqy_service_memory_bytes"), None);
    assert_eq!(value(&metrics, "xlqy_host_memory_available_bytes"), Some(900.0 * 1024.0));
}

#[test]
fn a_restarted_server_does_not_inherit_the_numbers_of_the_last_one() {
    // Arrange
    let mut state = running();

    // Act
    feed(&mut state, &[probe(T0 + 30, 42)], T0 + 30);
    let before_its_first_minute = state.metrics(relay(T0 + 30));
    feed(&mut state, &[stats(T0 + 70, 42, 1499, 1)], T0 + 70);
    let after = state.metrics(relay(T0 + 70));

    // Assert
    assert_eq!(value(&before_its_first_minute, "xlqy_frames_per_minute"), None);
    assert_eq!(value_of(&before_its_first_minute, "xlqy_worker_wait_seconds", &[("share", "half")]), None);
    assert_eq!(value(&after, "xlqy_frames_per_minute"), Some(1499.0));
}

#[test]
fn the_same_error_is_counted_per_minute_and_forgotten_after_it() {
    // Arrange
    let mut state = running();
    let labels = [("level", "warn"), ("reason", "timer")];
    let flood = vec![journal(T0 + 2, 41, TIMER); 150];

    // Act
    feed(&mut state, &flood, T0 + 2);
    let at_once = state.metrics(relay(T0 + 3));
    feed(&mut state, &[probe(T0 + 90, 41)], T0 + 90);
    let later = state.metrics(relay(T0 + 90));

    // Assert
    assert_eq!(value_of(&at_once, "xlqy_log_lines_per_minute", &labels), Some(150.0));
    assert_eq!(value_of(&later, "xlqy_log_lines_per_minute", &labels), Some(0.0));
    assert_eq!(value_of(&later, "xlqy_log_lines_total", &labels), Some(150.0));
}

#[test]
fn a_failed_save_is_an_increase_from_nought() {
    // Arrange
    let mut state = running();
    let before = value(&state.metrics(relay(T0 + 1)), "xlqy_save_failures_total");

    // Act
    feed(&mut state, &[journal(T0 + 5, 41, SAVE)], T0 + 5);

    // Assert
    let after = value(&state.metrics(relay(T0 + 5)), "xlqy_save_failures_total");
    assert_eq!((before, after), (Some(0.0), Some(1.0)));
}

#[test]
fn trouble_from_before_the_relay_started_is_not_counted() {
    // Arrange
    let mut state = State::default();

    // Act
    feed(&mut state, &[probe(T0, 41), journal(T0 - 30, 41, SAVE)], T0);

    // Assert
    assert_eq!(value(&state.metrics(relay(T0)), "xlqy_save_failures_total"), Some(0.0));
}

#[test]
fn what_happened_during_a_loss_is_counted_once() {
    // Arrange
    let mut state = running();
    let failure = journal(T0 + 20, 41, SAVE);
    feed(&mut state, std::slice::from_ref(&failure), T0 + 20);
    state.lost();

    // Act
    let resume_at = state.resume_at();
    let missed = journal(T0 + 40, 41, SAVE);
    feed(&mut state, &[probe(T0 + 60, 42), failure, missed], T0 + 60);

    // Assert
    assert_eq!(resume_at, Some(T0 as f64 + 20.25));
    assert_eq!(value(&state.metrics(relay(T0 + 60)), "xlqy_save_failures_total"), Some(2.0));
}

#[test]
fn a_broken_line_changes_no_number() {
    // Arrange
    let mut state = running();

    // Act
    feed(&mut state, &[stats(T0 + 61, 41, 1500, 9).replace("frames=1500", "frames=")], T0 + 61);

    // Assert
    let metrics = state.metrics(relay(T0 + 61));
    assert_eq!(value(&metrics, "xlqy_online_players"), Some(4.0));
    assert_eq!(value(&metrics, "xlqy_relay_unreadable_lines_total"), Some(1.0));
}
