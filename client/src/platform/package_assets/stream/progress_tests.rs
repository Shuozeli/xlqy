use super::progress::{Progress, LINGER_MS};
use crate::runtime::asset_loading::megabytes;

#[test]
fn idle_stream_shows_no_bar() {
    // Arrange
    let mut progress = Progress::default();

    // Act
    let view = progress.view(1_000);

    // Assert
    assert_eq!(view, None);
    assert_eq!(progress.batches(), 0);
}

#[test]
fn sized_fetches_report_bytes_and_requests() {
    // Arrange
    let mut progress = Progress::default();
    progress.start(0, Some(300));
    progress.start(0, Some(700));
    progress.finish(10, Some(300), Some(300));

    // Act
    let view = progress.view(20).expect("loading");

    // Assert
    assert_eq!((view.in_flight, view.finished, view.requests), (1, 1, 2));
    assert_eq!(view.total_bytes, Some(1_000));
    assert_eq!(view.received_bytes, 300);
    assert!((view.fraction - 0.3).abs() < 1e-6);
}

#[test]
fn an_unsized_fetch_falls_back_to_request_progress() {
    // Arrange
    let mut progress = Progress::default();
    progress.start(0, Some(100));
    progress.start(0, None);
    progress.start(0, None);
    progress.finish(5, None, Some(4_096));

    // Act
    let view = progress.view(6).expect("loading");

    // Assert
    assert_eq!(view.total_bytes, None);
    assert_eq!(view.received_bytes, 4_096);
    assert!((view.fraction - 1.0 / 3.0).abs() < 1e-6);
}

#[test]
fn a_failed_fetch_still_completes_the_batch() {
    // Arrange
    let mut progress = Progress::default();
    progress.start(0, Some(500));
    progress.finish(10, Some(500), None);

    // Act
    let view = progress.view(11).expect("lingering");

    // Assert
    assert_eq!((view.failed, view.in_flight), (1, 0));
    assert_eq!(view.received_bytes, 0);
    assert!((view.fraction - 1.0).abs() < 1e-6);
}

#[test]
fn finished_batch_lingers_then_hides() {
    // Arrange
    let mut progress = Progress::default();
    progress.start(0, Some(10));
    progress.finish(100, Some(10), Some(10));
    let lingering = progress.view(100 + LINGER_MS - 1);

    // Act
    let after = progress.view(100 + LINGER_MS);

    // Assert
    assert!(lingering.is_some_and(|view| view.fraction == 1.0));
    assert_eq!(after, None);
    assert_eq!(progress.last().map(|batch| batch.requests), Some(1));
}

#[test]
fn a_fetch_within_the_linger_continues_the_batch() {
    // Arrange
    let mut progress = Progress::default();
    progress.start(0, Some(10));
    progress.finish(100, Some(10), Some(10));

    // Act
    progress.start(100 + LINGER_MS / 2, Some(30));

    // Assert
    let view = progress.view(100 + LINGER_MS / 2).expect("loading");
    assert_eq!((view.finished, view.requests), (1, 2));
    assert_eq!(view.total_bytes, Some(40));
    assert_eq!(progress.batches(), 1);
}

#[test]
fn a_fetch_after_the_linger_starts_a_new_batch_from_zero() {
    // Arrange
    let mut progress = Progress::default();
    progress.start(0, Some(10));
    progress.finish(100, Some(10), Some(10));

    // Act
    progress.start(100 + LINGER_MS, Some(50));

    // Assert
    let view = progress.view(100 + LINGER_MS).expect("loading");
    assert_eq!((view.finished, view.requests), (0, 1));
    assert_eq!(view.total_bytes, Some(50));
    assert_eq!(progress.batches(), 2);
    assert_eq!(progress.last().map(|batch| batch.expected_bytes), Some(10));
}

#[test]
fn a_running_fetch_never_hides_the_bar() {
    // Arrange
    let mut progress = Progress::default();
    progress.start(0, None);

    // Act
    let view = progress.view(10 * LINGER_MS);

    // Assert
    assert!(view.is_some_and(|view| view.in_flight == 1 && view.fraction == 0.0));
}

#[test]
fn megabytes_print_one_decimal() {
    // Arrange
    let sizes = [0_u64, 1_572_864, 37 * 1024 * 1024];

    // Act
    let printed: Vec<String> = sizes.into_iter().map(megabytes).collect();

    // Assert
    assert_eq!(printed, ["0.0", "1.5", "37.0"]);
}

#[test]
fn the_time_left_follows_the_speed_so_far() {
    // Arrange: 4 of 24 MB in 10 seconds.
    const MB: u64 = 1024 * 1024;
    let mut progress = Progress::default();
    progress.start(1_000, Some(4 * MB));
    progress.start(1_000, Some(20 * MB));
    progress.finish(9_000, Some(4 * MB), Some(4 * MB));

    // Act
    let view = progress.view(11_000).expect("loading");

    // Assert
    assert_eq!(view.seconds_left, Some(50));
}

#[test]
fn no_time_is_told_before_the_speed_is_known_or_for_a_moment() {
    // Arrange: nothing finished; just started; almost done.
    let mut nothing_done = Progress::default();
    nothing_done.start(0, Some(500));
    let mut just_started = Progress::default();
    just_started.start(0, Some(500));
    just_started.start(0, Some(500));
    just_started.finish(1_000, Some(500), Some(500));
    let mut almost_done = Progress::default();
    almost_done.start(0, Some(900));
    almost_done.start(0, Some(100));
    almost_done.finish(9_000, Some(900), Some(900));

    // Act
    let left = [
        nothing_done.view(20_000),
        just_started.view(2_000),
        almost_done.view(9_500),
    ]
    .map(|view| view.expect("loading").seconds_left);

    // Assert
    assert_eq!(left, [None, None, None]);
}
