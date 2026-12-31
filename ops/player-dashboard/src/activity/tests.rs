use std::collections::HashMap;

use super::*;

fn log(ts: &str, message: &str) -> String {
    format!("{ts}Z  INFO xlqy3_server::ws: {message}")
}

fn ev(ts: &str, kind: Kind, character: &str, detail: &str) -> Event {
    Event { ts_ms: ts_ms(ts).unwrap(), kind, character: character.into(), account: String::new(), detail: detail.into() }
}

fn accounts(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs.iter().map(|(c, a)| (c.to_string(), a.to_string())).collect()
}

const BEIJING_MS: i64 = 8 * HOUR_MS;

#[test]
fn ts_ms_reads_utc_with_and_without_fraction() {
    // Act
    let whole = ts_ms("1970-01-02T00:00:01");
    let fraction = ts_ms("2026-12-07T04:39:06.908218");
    // Assert
    assert_eq!(whole, Some(DAY_MS + 1000));
    assert_eq!(fraction, Some(1_796_618_346_908));
}

#[test]
fn enter_line_with_colour_codes_and_journal_prefix_is_parsed() {
    // Arrange
    let line = "2026-12-07T04:39:06+00:00 host server[1]: \x1b[2m2026-12-07T04:39:06.908218Z\x1b[0m \x1b[32m INFO\x1b[0m \x1b[2mxlqy3_server::ws\x1b[0m\x1b[2m:\x1b[0m [ws] '甲侠客' in '杭州城'";
    // Act
    let event = parse_line(line);
    // Assert
    assert_eq!(event, Some(ev("2026-12-07T04:39:06.908218", Kind::Enter, "甲侠客", "杭州城")));
}

#[test]
fn wrong_password_refusal_keeps_reason_and_account() {
    // Arrange
    let line = log("2026-12-07T04:43:58", "login refused: wrong password account=acct-a");
    // Act
    let event = parse_line(&line).unwrap();
    // Assert
    assert_eq!((event.kind, event.detail.as_str(), event.account.as_str()), (Kind::Refused, "login refused: wrong password", "acct-a"));
}

#[test]
fn a_refusal_keeps_the_account_without_the_fields_after_it() {
    // Arrange
    let lines = [
        "login refused: too many wrong passwords account=acct-a wait=30",
        "login refused: per-IP concurrent account limit reached account=acct-a active_from_ip=5 limit=5",
        "login refused: invalid account name account=acct a",
    ];
    // Act
    let accounts = lines.map(|l| parse_line(&log("2026-12-07T04:43:58", l)).unwrap().account);
    // Assert
    assert_eq!(accounts, ["acct-a", "acct-a", "acct a"]);
}

#[test]
fn outdated_client_refusal_drops_the_version_field() {
    // Arrange
    let line = log("2026-12-07T04:43:58", "login refused: outdated client version=0.8.1");
    // Act
    let event = parse_line(&line).unwrap();
    // Assert
    assert_eq!((event.detail.as_str(), event.account.as_str()), ("login refused: outdated client", ""));
}

#[test]
fn unrelated_lines_are_ignored() {
    // Arrange
    let lines = [
        log("2026-12-07T04:43:58", "[ws] new connection"),
        "2026-12-07T04:43:58Z  INFO engine_host: owner held its state too long held_ms=61".to_string(),
        "-- cursor: s=abc".to_string(),
    ];
    // Act
    let parsed: Vec<Option<Event>> = lines.iter().map(|l| parse_line(l)).collect();
    // Assert
    assert_eq!(parsed, vec![None, None, None]);
}

#[test]
fn session_runs_from_enter_to_save_and_keeps_map_changes() {
    // Arrange
    let events = [
        ev("2026-12-07T10:00:00", Kind::Enter, "甲", "杭州城"),
        ev("2026-12-07T10:05:00", Kind::Enter, "甲", "天台山"),
        ev("2026-12-07T10:20:00", Kind::Save, "甲", ""),
    ];
    // Act
    let sessions = build_sessions(&events, &accounts(&[("甲", "acct-a")]));
    // Assert
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].maps, vec!["杭州城", "天台山"]);
    assert_eq!(sessions[0].end_ms.unwrap() - sessions[0].start_ms, 20 * 60_000);
    assert_eq!((sessions[0].account.as_str(), sessions[0].end), ("acct-a", End::By(Kind::Save)));
}

#[test]
fn server_start_ends_open_sessions_at_the_last_logged_event() {
    // Arrange
    let events = [
        ev("2026-12-07T10:00:00", Kind::Enter, "甲", "杭州城"),
        ev("2026-12-07T10:30:00", Kind::Enter, "乙", "杭州城"),
        ev("2026-12-07T12:00:00", Kind::ServerStart, "", ""),
    ];
    // Act
    let sessions = build_sessions(&events, &HashMap::new());
    // Assert
    let last = ts_ms("2026-12-07T10:30:00");
    assert!(sessions.iter().all(|s| s.end_ms == last && s.end == End::Server));
}

#[test]
fn entering_with_another_character_of_the_account_ends_the_first() {
    // Arrange
    let events = [
        ev("2026-12-07T10:00:00", Kind::Enter, "甲", "杭州城"),
        ev("2026-12-07T10:10:00", Kind::Enter, "甲二", "杭州城"),
    ];
    // Act
    let sessions = build_sessions(&events, &accounts(&[("甲", "acct-a"), ("甲二", "acct-a")]));
    // Assert
    assert_eq!((sessions[0].end_ms, sessions[0].end), (ts_ms("2026-12-07T10:10:00"), End::Switch));
    assert_eq!(sessions[1].end_ms, None);
}

#[test]
fn session_without_a_closing_line_is_still_online() {
    // Arrange
    let events = [ev("2026-12-07T10:00:00", Kind::Enter, "甲", "杭州城")];
    let now = ts_ms("2026-12-07T10:45:00").unwrap();
    // Act
    let session = build_sessions(&events, &HashMap::new()).remove(0);
    // Assert
    assert_eq!(session.end, End::Online);
    assert_eq!(session.end_or(now) - session.start_ms, 45 * 60_000);
}

#[test]
fn resume_line_links_the_account_to_the_next_character() {
    // Arrange
    let mut resume = ev("2026-12-07T10:00:00.100", Kind::Resume, "", "");
    resume.account = "acct-b".into();
    let events = [resume, ev("2026-12-07T10:00:00.300", Kind::Enter, "乙", "杭州城")];
    // Act
    let found = infer_accounts(&events, &HashMap::new());
    // Assert
    assert_eq!(found, accounts(&[("乙", "acct-b")]));
}

#[test]
fn session_across_local_midnight_counts_on_both_days() {
    // Arrange: 23:50 → 00:20 Beijing time
    let sessions = build_sessions(
        &[ev("2026-12-07T15:50:00", Kind::Enter, "甲", "杭州城"), ev("2026-12-07T16:20:00", Kind::Save, "甲", "")],
        &accounts(&[("甲", "acct-a")]),
    );
    let first = local_day(ts_ms("2026-12-07T15:00:00").unwrap(), BEIJING_MS);
    // Act
    let figures = daily(&sessions, &[first, first + 1], BEIJING_MS, ts_ms("2026-12-08T00:00:00").unwrap());
    // Assert
    assert!(figures.iter().all(|d| d.accounts.iter().eq(["acct-a"].iter())));
    assert_eq!(figures.iter().map(|d| d.play_ms).collect::<Vec<_>>(), vec![10 * 60_000, 20 * 60_000]);
    assert_eq!(figures[0].new_characters, vec!["甲"]);
    assert!(figures[1].new_characters.is_empty());
}

#[test]
fn peak_counts_overlapping_sessions_and_a_leave_before_an_enter() {
    // Arrange
    let sessions = build_sessions(
        &[
            ev("2026-12-07T10:00:00", Kind::Enter, "甲", "m"),
            ev("2026-12-07T10:05:00", Kind::Enter, "乙", "m"),
            ev("2026-12-07T10:10:00", Kind::Save, "甲", ""),
            ev("2026-12-07T10:10:00", Kind::Enter, "丙", "m"),
            ev("2026-12-07T10:30:00", Kind::Save, "乙", ""),
            ev("2026-12-07T10:30:00", Kind::Save, "丙", ""),
        ],
        &HashMap::new(),
    );
    let all: Vec<&Session> = sessions.iter().collect();
    // Act
    let found = peak(&all, ts_ms("2026-12-07T09:00:00").unwrap(), ts_ms("2026-12-07T11:00:00").unwrap(), 0);
    // Assert
    assert_eq!(found, (2, ts_ms("2026-12-07T10:05:00")));
}

#[test]
fn concurrency_steps_start_and_end_at_the_window() {
    // Arrange
    let sessions = build_sessions(
        &[ev("2026-12-07T10:00:00", Kind::Enter, "甲", "m"), ev("2026-12-07T10:30:00", Kind::Save, "甲", "")],
        &HashMap::new(),
    );
    let all: Vec<&Session> = sessions.iter().collect();
    let (start, end) = (ts_ms("2026-12-07T09:00:00").unwrap(), ts_ms("2026-12-07T11:00:00").unwrap());
    // Act
    let points = concurrency(&all, start, end, 0);
    // Assert
    assert_eq!(
        points,
        vec![(start, 0), (ts_ms("2026-12-07T10:00:00").unwrap(), 1), (ts_ms("2026-12-07T10:30:00").unwrap(), 0), (end, 0)]
    );
}

#[test]
fn account_rows_put_online_accounts_first() {
    // Arrange
    let sessions = build_sessions(
        &[
            ev("2026-12-07T10:00:00", Kind::Enter, "甲", "m"),
            ev("2026-12-07T10:30:00", Kind::Save, "甲", ""),
            ev("2026-12-07T09:00:00", Kind::Enter, "乙", "m"),
        ],
        &accounts(&[("甲", "acct-a"), ("乙", "acct-b")]),
    );
    // Act
    let rows = account_rows(&sessions, ts_ms("2026-12-07T11:00:00").unwrap(), 7);
    // Assert
    assert_eq!(rows.iter().map(|r| (r.account.as_str(), r.online)).collect::<Vec<_>>(), vec![("acct-b", true), ("acct-a", false)]);
    assert_eq!(rows[0].play_24h_ms, 2 * HOUR_MS);
}

#[test]
fn refusals_count_per_reason_and_local_day() {
    // Arrange
    let mut refused = ev("2026-12-07T17:00:00", Kind::Refused, "", "login refused: wrong password");
    refused.account = "acct-a".into();
    let day = local_day(refused.ts_ms, BEIJING_MS);
    // Act
    let table = refusals(&[refused.clone(), refused], &[day - 1, day], BEIJING_MS);
    // Assert
    assert_eq!(table.get("login refused: wrong password"), Some(&vec![0, 2]));
}
