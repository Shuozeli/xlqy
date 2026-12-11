use super::*;
use std::path::Path;

fn shipped_calendar() -> EventCalendar {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    EventCalendar::load(&data).expect("shipped event calendar")
}

fn date() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, 22).expect("date")
}

fn hours_of(rows: &[CalendarEventStatus], name: &str) -> Vec<String> {
    rows.iter()
        .filter(|row| row.name == name)
        .map(CalendarEventStatus::hours)
        .collect()
}

#[test]
fn every_minute_event_is_described_by_a_calendar_row() {
    // Arrange
    let described: Vec<MinuteEvent> = EVENTS
        .iter()
        .chain(ALL_DAY.iter())
        .flat_map(|row| row.events.iter().copied())
        .collect();

    // Act
    let missing: Vec<_> = crate::operations::calendar::EVENTS
        .iter()
        .filter(|info| !described.contains(&info.event))
        .map(|info| info.id)
        .collect();

    // Assert
    assert!(
        missing.is_empty(),
        "minute events without a calendar row: {missing:?}"
    );
}

#[test]
fn shipped_calendar_lists_the_always_open_caves_once_as_all_day() {
    // Arrange
    let calendar = shipped_calendar();

    // Act
    let rows = week_rows(&calendar, date());

    // Assert
    assert_eq!(rows.len(), 20);
    assert_eq!(hours_of(&rows, "七星洞二层"), ["全天开放"]);
    assert_eq!(hours_of(&rows, "花雨洞二层"), ["全天开放"]);
    assert!(rows.iter().all(|row| row.name != "七星洞二层·花雨洞二层"));
}

#[test]
fn a_calendar_without_always_open_shows_every_timed_window() {
    // Arrange
    let calendar = EventCalendar::default();

    // Act
    let rows = week_rows(&calendar, date());

    // Assert
    assert_eq!(rows.len(), EVENTS.len());
    assert!(rows.iter().all(|row| !row.all_day));
    assert_eq!(hours_of(&rows, "七星洞二层"), ["13:00-14:00"]);
}

#[test]
fn removed_chongyang_climb_is_not_listed() {
    // Arrange
    let calendar = shipped_calendar();

    // Act
    let rows = week_rows(&calendar, date());

    // Assert
    assert!(rows
        .iter()
        .all(|row| row.name != "重阳登高" && row.place != "武夷山"));
}

#[test]
fn windows_match_the_paying_script_windows_and_announcements() {
    // Arrange: 试炼白怪脚本 / 五行白怪死亡脚本 CheckTime 12-13 and 20-21,
    // 万邪岭死亡脚本 CheckTime 20-22; the minute scripts announce the same.
    let calendar = shipped_calendar();

    // Act
    let rows = week_rows(&calendar, date());

    // Assert
    assert_eq!(hours_of(&rows, "试炼幻境"), ["12:00-13:00", "20:00-21:00"]);
    assert_eq!(hours_of(&rows, "五行妖王"), ["12:00-13:00", "20:00-21:00"]);
    assert_eq!(hours_of(&rows, "万邪岭除邪"), ["20:00-22:00"]);
}

#[test]
fn all_day_rows_run_now_and_are_never_upcoming() {
    // Arrange
    let rows = week_rows(&shipped_calendar(), date());

    // Act
    let running = running_now(&rows, 1, 7 * 60);
    let upcoming = upcoming_today(&rows, 1, 7 * 60);

    // Assert
    assert_eq!(running.len(), 2);
    assert!(running.iter().all(|row| row.all_day));
    assert!(upcoming.iter().all(|row| !row.all_day));
    assert!(
        upcoming.iter().all(|row| row.weekday == 0),
        "Sunday rows skip Monday"
    );
}
