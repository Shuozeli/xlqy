use std::sync::Arc;

use super::flight::{Flights, Gate, Role};
use super::ledger::Ledger;
use super::lru::ByteLru;
use super::retry::{classify, next_delay, Outcome, DELAYS_MS};
use super::stats::StreamStats;

fn bytes(size: usize) -> Arc<Vec<u8>> {
    Arc::new(vec![0; size])
}

#[test]
fn lru_evicts_the_least_recently_used_file_first() {
    // Arrange
    let mut cache = ByteLru::new(30);
    cache.insert("a".into(), bytes(10));
    cache.insert("b".into(), bytes(10));
    cache.insert("c".into(), bytes(10));
    cache.get("a");

    // Act
    let evicted = cache.insert("d".into(), bytes(10));

    // Assert
    assert_eq!(evicted, 1);
    assert!(cache.get("b").is_none());
    assert!(cache.get("a").is_some() && cache.get("c").is_some());
    assert_eq!(cache.bytes(), 30);
}

#[test]
fn lru_never_retains_a_file_above_its_budget() {
    // Arrange
    let mut cache = ByteLru::new(8);

    // Act
    cache.insert("huge".into(), bytes(9));

    // Assert
    assert_eq!((cache.len(), cache.bytes()), (0, 0));
}

#[test]
fn a_second_request_for_a_running_fetch_follows_it() {
    // Arrange
    let mut flights = Flights::default();
    let first = flights.join("enemies/sheets/a.png");

    // Act
    let second = flights.join("enemies/sheets/a.png");

    // Assert
    assert_eq!((first, second), (Role::Lead, Role::Follow));
    assert!(flights.is_running("enemies/sheets/a.png"));
}

#[test]
fn a_landed_fetch_can_be_led_again() {
    // Arrange
    let mut flights = Flights::default();
    flights.join("a");

    // Act
    flights.land("a");

    // Assert
    assert_eq!(flights.join("a"), Role::Lead);
    assert_eq!(flights.len(), 1);
}

#[test]
fn the_gate_bounds_concurrent_fetches_and_tracks_the_peak() {
    // Arrange
    let mut gate = Gate::new(2);

    // Act
    let admitted = [gate.try_enter(), gate.try_enter(), gate.try_enter()];
    gate.leave();

    // Assert
    assert_eq!(admitted, [true, true, false]);
    assert_eq!((gate.active(), gate.peak()), (1, 2));
    assert!(gate.try_enter());
}

#[test]
fn statuses_classify_into_retry_outcomes() {
    // Arrange
    let statuses = [
        Some(200),
        Some(404),
        Some(410),
        Some(503),
        Some(429),
        Some(403),
        None,
    ];

    // Act
    let outcomes: Vec<_> = statuses.into_iter().map(classify).collect();

    // Assert
    use Outcome::*;
    assert_eq!(
        outcomes,
        [Ok, Missing, Missing, Transient, Transient, Rejected, Transient]
    );
}

#[test]
fn only_transient_failures_retry_with_growing_bounded_delays() {
    // Arrange
    let attempts = 0..=DELAYS_MS.len();

    // Act
    let delays: Vec<_> = attempts
        .map(|attempt| next_delay(Outcome::Transient, attempt))
        .collect();

    // Assert
    assert_eq!(
        delays,
        [
            Some(250),
            Some(1_000),
            Some(2_000),
            Some(4_000),
            Some(8_000),
            None
        ]
    );
    assert_eq!(next_delay(Outcome::Missing, 0), None);
    assert_eq!(next_delay(Outcome::Rejected, 0), None);
}

#[test]
fn the_ledger_evicts_stale_keys_then_the_oldest_over_budget() {
    // Arrange
    let mut ledger = Ledger::new(100);
    ledger.record("old/a".into(), 40, 1);
    ledger.record("v1/b".into(), 40, 2);
    ledger.record("v1/c".into(), 40, 3);
    ledger.record("v1/d".into(), 40, 4);
    ledger.touch("v1/b", 9);

    // Act
    let doomed = ledger.evictions(|key| key.starts_with("v1/"));

    // Assert: "old/a" is stale; then "v1/c" (oldest use) brings 120 -> 80.
    assert_eq!(doomed, ["old/a", "v1/c"]);
    assert_eq!(ledger.total(), 80);
    assert!(ledger.contains("v1/b") && ledger.contains("v1/d"));
}

#[test]
fn the_ledger_replaces_a_rerecorded_key_and_bounds_single_files() {
    // Arrange
    let mut ledger = Ledger::new(800);
    ledger.record("k".into(), 10, 1);

    // Act
    ledger.record("k".into(), 30, 2);

    // Assert
    assert_eq!((ledger.len(), ledger.total()), (1, 30));
    assert!(ledger.admits(100));
    assert!(!ledger.admits(101));
}

#[test]
fn local_share_counts_memory_coalesced_and_store_answers() {
    // Arrange
    let stats = StreamStats {
        requests: 10,
        memory_hits: 3,
        coalesced: 2,
        store_hits: 1,
        ..StreamStats::default()
    };

    // Act
    let share = stats.local_share();

    // Assert
    assert!((share - 0.6).abs() < 1e-9);
    assert_eq!(StreamStats::default().local_share(), 0.0);
}

#[test]
fn the_render_report_flattens_counters_beside_cache_sizes() {
    // Arrange
    let report = super::stats::StreamReport {
        counters: StreamStats {
            requests: 4,
            store_hits: 1,
            ..StreamStats::default()
        },
        store_enabled: true,
        ..Default::default()
    };

    // Act
    let value = serde_json::to_value(report).unwrap();

    // Assert
    assert_eq!(value["requests"], 4);
    assert_eq!(value["store_hits"], 1);
    assert_eq!(value["store_enabled"], true);
    assert!(value["package_bytes"].is_null());
}

#[test]
fn frame_load_times_are_counted_per_path() {
    // Arrange
    let mut stats = StreamStats::default();

    // Act
    stats.record_frame(super::stats::FramePath::Xsf, 300);
    stats.record_frame(super::stats::FramePath::Xsf, 100);
    stats.record_frame(super::stats::FramePath::Streamed, 9_000);

    // Assert
    assert_eq!((stats.xsf_frames, stats.xsf_frame_us, stats.xsf_frame_max_us), (2, 400, 300));
    assert_eq!((stats.streamed_frames, stats.streamed_frame_max_us), (1, 9_000));
    assert_eq!(stats.sheet_frames, 0);
}

#[test]
fn static_image_loads_add_up_with_their_fetch_and_decode_parts() {
    // Arrange
    let mut stats = StreamStats::default();
    let load = |total_us, from_map_pack| super::stats::StaticLoad { total_us, fetch_us: 10, decode_us: 20, from_map_pack };

    // Act
    stats.record_static(load(500, true));
    stats.record_static(load(900, false));

    // Assert
    assert_eq!((stats.static_images, stats.static_image_us, stats.static_image_max_us), (2, 1_400, 900));
    assert_eq!((stats.static_fetch_us, stats.static_decode_us, stats.map_pack_images), (20, 40, 1));
}
