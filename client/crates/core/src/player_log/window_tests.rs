//! Desktop 日志 window: open/filter/scroll paging, live append, projection,
//! and the session reset, through the shared `reduce`.

use super::*;
use crate::{reduce, ServerAction, UiEvent, UiModel, WindowId};

fn entry(seq: u64, category: LogCategory) -> LogEntry {
    LogEntry {
        seq,
        // 2026-11-17 06:03:00 UTC = 14:03 in UTC+8.
        at_unix_ms: 1_794_895_380_000 + seq,
        category,
        text: format!("entry {seq}"),
        ..LogEntry::default()
    }
}

fn page(request_before_seq: u64, newest: u64, count: u64, next: u64) -> LogPage {
    LogPage {
        entries: (0..count)
            .map(|offset| entry(newest - offset, LogCategory::Combat))
            .collect(),
        request_before_seq,
        category: LogCategory::All,
        next_before_seq: next,
        throttled: false,
    }
}

fn requests(actions: &[ServerAction]) -> Vec<LogRequest> {
    actions
        .iter()
        .filter_map(|action| match action {
            ServerAction::RequestPlayerLog(request) => Some(*request),
            _ => None,
        })
        .collect()
}

fn request(before_seq: u64, category: LogCategory) -> LogRequest {
    LogRequest {
        before_seq,
        limit: LOG_PAGE_SIZE,
        category,
    }
}

fn opened_with(newest: u64, count: u64, next: u64) -> UiModel {
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::PlayerLog));
    let first = page(0, newest, count, next);
    reduce(&mut model, UiEvent::PlayerLog(PlayerLogEvent::Page(first)));
    model
}

#[test]
fn opening_the_window_requests_the_newest_page_once() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    let first = reduce(&mut model, UiEvent::ToggleWindow(WindowId::PlayerLog));
    reduce(&mut model, UiEvent::ToggleWindow(WindowId::PlayerLog));
    let reopened = reduce(&mut model, UiEvent::OpenWindow(WindowId::PlayerLog));

    // Assert
    assert_eq!(requests(&first), [request(0, LogCategory::All)]);
    assert!(
        requests(&reopened).is_empty(),
        "the first page is in flight"
    );
    assert!(model.is_open(WindowId::PlayerLog));
}

#[test]
fn view_shows_ten_rows_newest_first_with_time_and_category() {
    // Arrange
    let model = opened_with(40, 30, 11);

    // Act
    let view = crate::build_view(&model, &crate::WorldSnapshot::default());

    // Assert
    let view = view.player_log.expect("日志 window projected");
    assert_eq!(view.rows.len(), LOG_VISIBLE_ROWS);
    assert_eq!(view.rows[0].seq, 40);
    assert_eq!(view.rows[0].time, "11-17 14:03");
    assert_eq!(view.rows[0].category, "战斗");
    assert_eq!(view.rows[0].text, "entry 40");
    assert_eq!((view.scroll, view.total), (0, 30));
    assert!(view.has_more && !view.loading);
}

#[test]
fn closed_window_is_not_projected() {
    // Arrange
    let mut model = opened_with(40, 30, 11);
    reduce(&mut model, UiEvent::CloseWindow(WindowId::PlayerLog));

    // Act
    let view = crate::build_view(&model, &crate::WorldSnapshot::default());

    // Assert
    assert!(view.player_log.is_none());
}

#[test]
fn scrolling_near_the_oldest_entry_requests_the_next_page() {
    // Arrange
    let mut model = opened_with(40, 30, 11);

    // Act
    let early = reduce(&mut model, UiEvent::PlayerLog(PlayerLogEvent::Scroll(5)));
    let near_end = reduce(&mut model, UiEvent::PlayerLog(PlayerLogEvent::Scroll(99)));

    // Assert
    assert!(requests(&early).is_empty());
    assert_eq!(requests(&near_end), [request(11, LogCategory::All)]);
    assert_eq!(model.player_log.scroll(), 20, "clamped to the last screen");
}

#[test]
fn a_category_restarts_paging_at_the_top() {
    // Arrange
    let mut model = opened_with(40, 30, 11);
    reduce(&mut model, UiEvent::PlayerLog(PlayerLogEvent::Scroll(7)));
    let death = PlayerLogEvent::SelectFilter(LogCategory::Death);

    // Act
    let actions = reduce(&mut model, UiEvent::PlayerLog(death));

    // Assert
    assert_eq!(requests(&actions), [request(0, LogCategory::Death)]);
    assert_eq!(model.player_log.scroll(), 0);
    assert!(model.player_log.log().entries().is_empty());
}

#[test]
fn intents_are_ignored_while_the_window_is_closed() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    let filter = PlayerLogEvent::SelectFilter(LogCategory::Gold);
    let filtered = reduce(&mut model, UiEvent::PlayerLog(filter));
    let scrolled = reduce(&mut model, UiEvent::PlayerLog(PlayerLogEvent::Scroll(3)));

    // Assert
    assert!(filtered.is_empty() && scrolled.is_empty());
    assert_eq!(model.player_log.log().filter(), LogCategory::All);
}

#[test]
fn live_entries_go_on_top_and_keep_a_scrolled_list_in_place() {
    // Arrange
    let mut top = opened_with(40, 30, 11);
    let mut scrolled = opened_with(40, 30, 11);
    reduce(&mut scrolled, UiEvent::PlayerLog(PlayerLogEvent::Scroll(4)));
    let fresh = || vec![entry(41, LogCategory::Gold), entry(42, LogCategory::Item)];

    // Act
    reduce(
        &mut top,
        UiEvent::PlayerLog(PlayerLogEvent::Append(fresh())),
    );
    reduce(
        &mut scrolled,
        UiEvent::PlayerLog(PlayerLogEvent::Append(fresh())),
    );

    // Assert
    let top_view = top.player_log.view();
    assert_eq!((top_view.rows[0].seq, top_view.scroll), (42, 0));
    let scrolled_view = scrolled.player_log.view();
    assert_eq!((scrolled_view.rows[0].seq, scrolled_view.scroll), (36, 6));
}

#[test]
fn session_reset_forgets_entries_and_closes_the_window() {
    // Arrange
    let mut model = opened_with(40, 30, 11);

    // Act
    let actions = reduce(&mut model, UiEvent::PlayerLog(PlayerLogEvent::Reset));

    // Assert
    assert!(actions.is_empty());
    assert!(!model.is_open(WindowId::PlayerLog));
    assert!(!model.z_order.contains(&WindowId::PlayerLog));
    assert_eq!(model.player_log, PlayerLogWindow::default());
}

#[test]
fn time_text_crosses_days_months_and_years_in_utc_plus_8() {
    // Arrange
    let cases = [
        (0, "01-01 08:00"),
        // 2024-02-29 15:59:59 UTC = 23:59 on the leap day.
        (1_709_222_399_000, "02-29 23:59"),
        // 2026-12-31 16:30 UTC = 00:30 on New Year's Day.
        (1_798_734_600_000, "01-01 00:30"),
    ];

    // Act
    let texts: Vec<String> = cases.iter().map(|(ms, _)| log_time_text(*ms)).collect();

    // Assert
    let expected: Vec<&str> = cases.iter().map(|(_, text)| *text).collect();
    assert_eq!(texts, expected);
}
