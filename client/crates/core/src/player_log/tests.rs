use super::*;

fn entry(seq: u64, category: LogCategory) -> LogEntry {
    LogEntry {
        seq,
        category,
        text: format!("entry {seq}"),
        ..LogEntry::default()
    }
}

fn page(request_before_seq: u64, seqs: &[u64], next_before_seq: u64) -> LogPage {
    LogPage {
        entries: seqs
            .iter()
            .map(|seq| entry(*seq, LogCategory::Combat))
            .collect(),
        request_before_seq,
        category: LogCategory::All,
        next_before_seq,
        throttled: false,
    }
}

fn seqs(log: &PlayerLog) -> Vec<u64> {
    log.entries().iter().map(|entry| entry.seq).collect()
}

#[test]
fn open_requests_the_newest_page_once() {
    // Arrange
    let mut log = PlayerLog::default();

    // Act
    let first = log.open();
    let again = log.open();

    // Assert
    assert_eq!(
        first,
        Some(LogRequest {
            before_seq: 0,
            limit: LOG_PAGE_SIZE,
            category: LogCategory::All
        })
    );
    assert_eq!(again, None);
    assert!(log.loading());
}

#[test]
fn pages_append_older_entries_and_follow_the_cursor() {
    // Arrange
    let mut log = PlayerLog::default();
    log.open();
    log.apply_page(page(0, &[9, 8, 7], 7));

    // Act
    let more = log.load_more();
    log.apply_page(page(7, &[6, 5], 0));

    // Assert
    assert_eq!(more.map(|request| request.before_seq), Some(7));
    assert_eq!(seqs(&log), [9, 8, 7, 6, 5]);
    assert!(!log.has_more());
    assert_eq!(log.load_more(), None);
}

#[test]
fn stale_or_foreign_pages_are_ignored() {
    // Arrange
    let mut log = PlayerLog::default();
    log.set_filter(LogCategory::Upgrade);

    // Act
    let other_filter = log.apply_page(page(0, &[3], 0));
    let mut wrong_cursor = page(5, &[3], 0);
    wrong_cursor.category = LogCategory::Upgrade;
    let stale = log.apply_page(wrong_cursor);

    // Assert
    assert!(!other_filter && !stale);
    assert!(log.entries().is_empty());
    assert!(log.loading());
}

#[test]
fn throttled_page_allows_asking_again() {
    // Arrange
    let mut log = PlayerLog::default();
    log.open();
    let mut throttled = page(0, &[], 0);
    throttled.throttled = true;

    // Act
    log.apply_page(throttled);

    // Assert
    assert!(!log.loading());
    assert!(log.has_more());
    assert!(log.open().is_some());
}

#[test]
fn filter_change_starts_over_with_that_category() {
    // Arrange
    let mut log = PlayerLog::default();
    log.open();
    log.apply_page(page(0, &[4, 3], 0));

    // Act
    let request = log.set_filter(LogCategory::Gold);

    // Assert
    assert_eq!(
        request.map(|request| request.category),
        Some(LogCategory::Gold)
    );
    assert!(log.entries().is_empty());
    assert_eq!(log.filter(), LogCategory::Gold);
}

#[test]
fn live_entries_are_prepended_once_and_filtered() {
    // Arrange
    let mut log = PlayerLog::default();
    log.set_filter(LogCategory::Combat);
    let mut first = page(0, &[5], 0);
    first.category = LogCategory::Combat;
    log.apply_page(first);

    // Act
    let changed = log.apply_append(vec![
        entry(5, LogCategory::Combat),
        entry(6, LogCategory::Gold),
        entry(7, LogCategory::Combat),
    ]);

    // Assert
    assert!(changed);
    assert_eq!(seqs(&log), [7, 5]);
}

#[test]
fn live_entries_before_the_first_page_wait_for_it() {
    // Arrange
    let mut log = PlayerLog::default();

    // Act
    let changed = log.apply_append(vec![entry(1, LogCategory::Combat)]);

    // Assert
    assert!(!changed);
    assert!(log.entries().is_empty());
}

#[test]
fn kept_entries_are_capped_at_the_server_ring_size() {
    // Arrange
    let mut log = PlayerLog::default();
    log.open();
    let newest: Vec<u64> = (1..=LOG_CAPACITY as u64 + 10).rev().collect();

    // Act
    log.apply_page(page(0, &newest, 0));

    // Assert
    assert_eq!(log.entries().len(), LOG_CAPACITY);
    assert!(log.has_more());
}

#[test]
fn categories_map_wire_values_and_labels() {
    // Arrange
    let values = [0_u8, 4, 10, 99];

    // Act
    let labels = values.map(|value| LogCategory::from_wire(value).label());

    // Assert
    assert_eq!(labels, ["全部", "强化", "系统", "全部"]);
    assert_eq!(LogCategory::Death.wire_value(), 8);
}
