use std::path::PathBuf;

use super::*;
use crate::activity::{ts_ms, Kind};

fn ev(ts: &str, kind: Kind, character: &str, account: &str, detail: &str) -> Event {
    Event {
        ts_ms: ts_ms(ts).unwrap(),
        kind,
        character: character.into(),
        account: account.into(),
        detail: detail.into(),
    }
}

fn character(account: &str, name: &str, level: i64, deleted: bool) -> Character {
    Character {
        account: account.into(),
        name: name.into(),
        deleted,
        level: Some(level),
        profession: "Taoist".into(),
        asc_class: "Fourth".into(),
        online_secs: Some(7200),
        saved_at_ms: None,
        map: "杭州城".into(),
    }
}

/// A small, fixed history: two days, an online player, a hostile name, a
/// refused login and a deleted character.
pub fn sample() -> (Vec<Event>, Vec<Character>, Status, i64) {
    let events = vec![
        ev("2026-12-06T02:00:00", Kind::ServerStart, "", "", ""),
        ev("2026-12-06T10:00:00", Kind::Enter, "甲侠客", "", "杭州城"),
        ev("2026-12-06T10:20:00", Kind::Enter, "甲侠客", "", "天台山"),
        ev("2026-12-06T11:00:00", Kind::Save, "甲侠客", "", ""),
        ev("2026-12-07T15:50:00", Kind::Enter, "<img src=x onerror=alert(1)>", "", "花雨洞"),
        ev("2026-12-07T16:20:00", Kind::Leave, "<img src=x onerror=alert(1)>", "", "client quit"),
        ev("2026-12-07T16:20:00", Kind::Save, "<img src=x onerror=alert(1)>", "", ""),
        ev("2026-12-07T17:00:00", Kind::Refused, "", "acct-c", "login refused: wrong password"),
        ev("2026-12-07T23:00:00", Kind::Resume, "", "acct-a", ""),
        ev("2026-12-07T23:00:01", Kind::Enter, "甲侠客", "", "杭州城"),
    ];
    let characters = vec![
        character("acct-a", "甲侠客", 120, false),
        character("acct-b", "<img src=x onerror=alert(1)>", 1, false),
        character("acct-c", "旧角色", 60, true),
    ];
    let status = Status {
        ingest_ok_ms: ts_ms("2026-12-07T23:55:00"),
        snapshot_ms: ts_ms("2026-12-07T23:55:00"),
        last_attempt_ms: ts_ms("2026-12-07T23:55:00"),
        last_error: String::new(),
        collecting: false,
        interval_secs: 300,
    };
    (events, characters, status, ts_ms("2026-12-08T00:00:00").unwrap())
}

fn encode_sample() -> Vec<u8> {
    let (events, characters, status, now) = sample();
    encode(&Inputs {
        events: &events,
        characters: &characters,
        accounts_total: Some(3),
        status: &status,
        now_ms: now,
        tz_offset_minutes: 480,
        chart_days: 30,
    })
}

#[test]
fn report_carries_the_identifier_and_the_figures() {
    // Act
    let bytes = encode_sample();
    // Assert
    assert!(fb::report_buffer_has_identifier(&bytes));
    let report = fb::root_as_report(&bytes).unwrap();
    assert_eq!(report.tz_offset_minutes(), 480);
    assert_eq!((report.accounts_total(), report.characters_total()), (3, 2));
    assert_eq!(report.days().unwrap().len(), 3, "12-06 .. 12-08 Beijing");
    assert_eq!((report.active_today(), report.active_yesterday(), report.active_7d()), (2, 1, 2));
    let online = report.online().unwrap();
    assert_eq!(online.len(), 1);
    assert_eq!((online.get(0).character(), online.get(0).account()), (Some("甲侠客"), Some("acct-a")));
    assert_eq!(online.get(0).end(), fb::SessionEnd::Online);
    assert_eq!(online.get(0).end_ms(), -1);
}

#[test]
fn sessions_carry_maps_and_how_they_ended() {
    // Act
    let bytes = encode_sample();
    // Assert
    let report = fb::root_as_report(&bytes).unwrap();
    let sessions = report.sessions().unwrap();
    let ends: Vec<_> = sessions.iter().map(|s| (s.character().unwrap().to_string(), s.end())).collect();
    assert_eq!(
        ends,
        vec![
            ("甲侠客".to_string(), fb::SessionEnd::Online),
            ("<img src=x onerror=alert(1)>".to_string(), fb::SessionEnd::Leave),
            ("甲侠客".to_string(), fb::SessionEnd::Save),
        ]
    );
    let maps: Vec<&str> = sessions.get(2).maps().unwrap().iter().collect();
    assert_eq!(maps, vec!["杭州城", "天台山"]);
}

#[test]
fn refusals_line_up_with_their_days() {
    // Act
    let bytes = encode_sample();
    // Assert
    let report = fb::root_as_report(&bytes).unwrap();
    let days: Vec<i64> = report.refusal_days().unwrap().iter().collect();
    assert_eq!(days.len(), 3);
    let refusal = report.refusals().unwrap().get(0);
    assert_eq!(refusal.reason(), Some("login refused: wrong password"));
    // 2026-12-07T17:00Z is 01:00 on 12-08 in Beijing, the third day.
    assert_eq!(refusal.counts().unwrap().iter().collect::<Vec<u32>>(), vec![0, 0, 1]);
}

/// The web app's tests decode this exact report (`web/src/fixtures/`).
/// Regenerate after a schema or report change:
/// `UPDATE_FIXTURES=1 cargo test --release sample_report_fixture`.
#[test]
fn sample_report_fixture_is_current() {
    // Arrange
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("web/src/fixtures/sample-report.bin");
    // Act
    let bytes = encode_sample();
    // Assert
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &bytes).unwrap();
    }
    let committed = std::fs::read(&path).unwrap_or_default();
    assert!(committed == bytes, "{} is stale: run UPDATE_FIXTURES=1 cargo test --release sample_report_fixture", path.display());
}
