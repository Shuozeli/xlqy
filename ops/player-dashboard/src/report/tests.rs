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
        revision: 7,
        level: Some(level),
        profession: "Taoist".into(),
        asc_class: "Fourth".into(),
        online_secs: Some(7200),
        saved_at_ms: ts_ms("2026-12-07T23:58:00"),
        map: "杭州城".into(),
        x: Some(10139),
        y: Some(10265),
        gold: Some(474_441),
        exp: Some(920_000),
        vending: false,
        guild: String::new(),
    }
}

fn entry(ts: &str, seq: i64, kind: &str, category: &str, subject: &str, quantity: i64) -> LogEntry {
    LogEntry {
        account: "acct-a".into(),
        character: "甲侠客".into(),
        seq,
        at_ms: ts_ms(ts).unwrap(),
        category: category.into(),
        kind: kind.into(),
        subject: subject.into(),
        place: "杭州城".into(),
        quantity,
        ..LogEntry::default()
    }
}

/// A small, fixed history: two days, an online player who is 挂机 against
/// 小妖, a hostile name, a refused login and a deleted character.
pub struct Sample {
    pub events: Vec<Event>,
    pub characters: Vec<Character>,
    pub entries: Vec<LogEntry>,
    pub points: Vec<(String, String, StatePoint)>,
    pub presence: Vec<Presence>,
    pub status: Status,
    pub now: i64,
}

pub fn sample() -> Sample {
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
    let mut level_up = entry("2026-12-07T23:40:00", 3, "PlayerLevelUp", "Level", "", 0);
    level_up.after = 120;
    let entries = vec![
        entry("2026-12-07T23:05:00", 1, "AssistantStarted", "System", "", 0),
        entry("2026-12-07T23:30:00", 2, "Pickup", "Drop", "金创药", 2),
        level_up,
        entry("2026-12-07T23:52:00", 4, "Kill", "Combat", "小妖", 120),
        entry("2026-12-07T23:55:00", 5, "Kill", "Combat", "小妖", 120),
        entry("2026-12-07T23:58:00", 6, "Kill", "Combat", "小妖", 130),
    ];
    let point = |ts: &str, x: i64| StatePoint {
        at_ms: ts_ms(ts).unwrap(),
        level: Some(120),
        exp: Some(920_000),
        gold: Some(474_441),
        map: "杭州城".into(),
        x: Some(x),
        y: Some(10265),
    };
    let points = vec![
        ("acct-a".into(), "甲侠客".into(), point("2026-12-07T23:50:00", 10100)),
        ("acct-a".into(), "甲侠客".into(), point("2026-12-07T23:58:00", 10139)),
    ];
    let status = Status {
        following: true,
        follow_since_ms: ts_ms("2026-12-07T20:00:00"),
        last_line_ms: ts_ms("2026-12-07T23:00:01"),
        poll_ok_ms: ts_ms("2026-12-07T23:59:55"),
        poll_secs: 10,
        last_attempt_ms: ts_ms("2026-12-07T23:59:55"),
        follow_error: String::new(),
        poll_error: String::new(),
        log_error: String::new(),
    };
    let presence_at = |ts: &str, x: i64, commands: &str| Presence {
        ts_ms: ts_ms(ts).unwrap(),
        character: "甲侠客".into(),
        map: "杭州城".into(),
        x: Some(x),
        y: Some(10265),
        level: Some(120),
        life: Some(800),
        life_max: Some(1000),
        mana: Some(50),
        mana_max: Some(80),
        commands: commands.into(),
        ..Presence::default()
    };
    let presence = vec![
        presence_at("2026-12-07T23:58:40", 10139, "Move:1"),
        presence_at("2026-12-07T23:59:40", 10139, "Attack:3"),
        presence_at("2026-12-07T23:59:50", 10140, "Attack:1,Move:2"),
    ];
    Sample { events, characters, entries, points, presence, status, now: ts_ms("2026-12-08T00:00:00").unwrap() }
}

fn encode_sample() -> Vec<u8> {
    let s = sample();
    let feed: Vec<LogEntry> = s.entries.iter().rev().cloned().collect();
    encode(&Inputs {
        events: &s.events,
        characters: &s.characters,
        accounts_total: Some(3),
        status: &s.status,
        now_ms: s.now,
        tz_offset_minutes: 480,
        chart_days: 30,
        version: 42,
        recent_entries: &s.entries,
        recent_points: &s.points,
        feed: &feed,
        presence: &s.presence,
        feedback: FeedbackStatus::of(&sample_inbox(), &sample_triage()),
    })
}

/// Three reports, one of them decided; the odd one is all plain text.
fn sample_inbox() -> Inbox {
    let report = |id: i64, ts: &str, character: &str, text: &str| crate::feedback::Report {
        source: crate::feedback::GAME,
        id,
        at_ms: ts_ms(ts).unwrap(),
        account: "acct-a".into(),
        character: character.into(),
        level: 60,
        map: "天台山".into(),
        x: 4521,
        y: 880,
        text: text.into(),
        details: "3.0.2 | Windows 11 | 示例显卡 | 60 fps | 1280x720".into(),
    };
    Inbox {
        reports: vec![
            report(3, "2026-12-07T23:30:00", "甲侠客", "骑乘时点背包\n画面会黑一下"),
            report(2, "2026-12-07T22:00:00", "<b>乙</b>", "<img src=x onerror=alert(2)> \"引号\" \u{1f}"),
            report(1, "2026-12-07T21:00:00", "甲侠客", "进天台山卡住"),
        ],
        total: 3,
        read_ok_ms: ts_ms("2026-12-07T23:59:55"),
        version: 7,
        ..Inbox::default()
    }
}

fn sample_triage() -> HashMap<i64, Triage> {
    let triage = Triage {
        report_ms: ts_ms("2026-12-07T21:00:00").unwrap(),
        state: State::Fixed,
        note: "3.0.3 修了".into(),
        changed_ms: ts_ms("2026-12-07T23:00:00").unwrap(),
    };
    HashMap::from([(1, triage)])
}

fn encode_sample_detail() -> Vec<u8> {
    let s = sample();
    let sessions = sessions(&s.events, &s.characters);
    let mine: Vec<&Session> = sessions.iter().rev().filter(|x| x.character == "甲侠客").collect();
    let newest_first: Vec<LogEntry> = s.entries.iter().rev().take(4).cloned().collect();
    let online = mine
        .iter()
        .find(|x| x.end_ms.is_none())
        .map(|x| online(x, Some(&s.characters[0]), &s.entries, &s.points, &s.presence, s.now));
    let trail: Vec<StatePoint> = s.points.iter().map(|(_, _, p)| p.clone()).collect();
    encode_detail(&DetailInputs {
        now_ms: s.now,
        character: &s.characters[0],
        online,
        entries: &newest_first,
        next_before_ms: 3,
        sessions: &mine,
        play_7d_ms: 3 * act::HOUR_MS,
        window_days: 7,
        window_entries: &s.entries,
        trail: &trail,
    })
}

#[test]
fn report_carries_the_identifier_and_the_figures() {
    // Act
    let bytes = encode_sample();
    // Assert
    assert!(fb::report_buffer_has_identifier(&bytes));
    let report = fb::root_as_report(&bytes).unwrap();
    assert_eq!((report.tz_offset_minutes(), report.version()), (480, 42));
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
fn online_players_show_what_they_are_doing_and_their_rates() {
    // Act
    let bytes = encode_sample();
    // Assert
    let report = fb::root_as_report(&bytes).unwrap();
    let player = report.online_players().unwrap().get(0);
    assert_eq!(player.session().unwrap().character(), Some("甲侠客"));
    assert_eq!((player.doing(), player.doing_detail()), (fb::Doing::Auto, Some("小妖×3")));
    assert_eq!(player.since_ms(), ts_ms("2026-12-07T23:05:00").unwrap());
    assert_eq!((player.kills_10m(), player.kills_1h(), player.exp_1h()), (3, 3, 370));
    let recent: Vec<&str> = player.recent().unwrap().iter().map(|e| e.text().unwrap()).collect();
    assert_eq!(recent[..2], ["击败了小妖，经验+130", "击败了小妖，经验+120"]);
}

#[test]
fn characters_carry_their_saved_place_and_money() {
    // Act
    let bytes = encode_sample();
    // Assert
    let report = fb::root_as_report(&bytes).unwrap();
    let first = report.characters().unwrap().get(0);
    assert_eq!((first.map(), first.x(), first.y()), (Some("杭州城"), 10139, 10265));
    assert_eq!((first.gold(), first.exp(), first.vending()), (474_441, 920_000, false));
}

#[test]
fn feed_lists_the_newest_entries_with_their_lines() {
    // Act
    let bytes = encode_sample();
    // Assert
    let report = fb::root_as_report(&bytes).unwrap();
    let feed: Vec<(&str, &str)> =
        report.feed().unwrap().iter().map(|e| (e.category().unwrap(), e.text().unwrap())).collect();
    assert_eq!(feed[0], ("Combat", "击败了小妖，经验+130"));
    assert_eq!(feed[3], ("Level", "等级提升到120级"));
    assert_eq!(feed[4], ("Drop", "拾取了金创药×2"));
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

#[test]
fn status_joins_the_errors() {
    // Arrange
    let status = Status { follow_error: "ssh exited".into(), poll_error: "timeout".into(), log_error: "no file".into(), ..Status::default() };
    // Act
    let text = status.last_error();
    // Assert
    assert_eq!(text, "live log: ssh exited; save poll: timeout; 日志: no file");
}

#[test]
fn detail_carries_a_page_of_entries_and_the_tallies() {
    // Act
    let bytes = encode_sample_detail();
    // Assert
    assert!(flatbuffers::buffer_has_identifier(&bytes, DETAIL_IDENTIFIER, false));
    let detail = flatbuffers::root::<fb::PlayerDetail>(&bytes).unwrap();
    assert_eq!(detail.character().unwrap().name(), Some("甲侠客"));
    assert_eq!((detail.entries().unwrap().len(), detail.next_before_ms()), (4, 3));
    let kills = detail.kills().unwrap().get(0);
    assert_eq!((kills.name(), kills.count(), kills.total()), (Some("小妖"), 3, 370));
    assert_eq!(detail.items().unwrap().get(0).name(), Some("金创药"));
    assert_eq!(detail.levels().unwrap().get(0).level(), 120);
    assert_eq!(detail.online().unwrap().doing(), fb::Doing::Auto);
    assert_eq!(detail.trail().unwrap().len(), 2);
}

#[test]
fn moving_counts_only_a_changed_position() {
    // Arrange
    let s = sample();
    let mut points = s.points.clone();
    points[1].2.x = points[0].2.x;
    let still: Vec<&StatePoint> = points.iter().map(|(_, _, p)| p).collect();
    let walked: Vec<&StatePoint> = s.points.iter().map(|(_, _, p)| p).collect();
    // Act
    let (a, b) = (moved_ms(&still, 0), moved_ms(&walked, 0));
    // Assert
    assert_eq!((a, b), (None, ts_ms("2026-12-07T23:58:00")));
}

/// The web app's tests decode these exact bodies (`web/src/fixtures/`).
/// Regenerate after a schema or report change:
/// `UPDATE_FIXTURES=1 cargo test --release sample_fixtures`.
#[test]
fn sample_fixtures_are_current() {
    // Arrange
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("web/src/fixtures");
    // Act
    let bodies = [
        ("sample-report.bin", encode_sample()),
        ("sample-detail.bin", encode_sample_detail()),
        ("sample-feedback.bin", encode_feedback(&sample_inbox(), &sample_triage())),
    ];
    // Assert
    for (name, bytes) in bodies {
        let path = dir.join(name);
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, &bytes).unwrap();
        }
        let committed = std::fs::read(&path).unwrap_or_default();
        assert!(committed == bytes, "{} is stale: run UPDATE_FIXTURES=1 cargo test --release sample_fixtures", path.display());
    }
}

#[test]
fn online_players_carry_their_live_presence_and_last_minute_commands() {
    // Act
    let bytes = encode_sample();
    // Assert
    let report = fb::root_as_report(&bytes).unwrap();
    let live = report.online_players().unwrap().get(0).live().unwrap();
    assert_eq!((live.map(), live.x(), live.life(), live.life_max()), (Some("杭州城"), 10140, 800, 1000));
    assert_eq!(live.commands(), Some("Attack:4,Move:2"), "23:58:40 is older than a minute");
    assert_eq!(live.at_ms(), ts_ms("2026-12-07T23:59:50").unwrap());
}

#[test]
fn report_counts_the_new_feedback_but_carries_none_of_it() {
    // Act
    let bytes = encode_sample();
    // Assert
    let report = fb::root_as_report(&bytes).unwrap();
    let feedback = report.feedback().unwrap();
    assert_eq!((feedback.version(), feedback.new_count(), feedback.no_file()), (7, 2, false));
    assert_eq!(feedback.last_error(), Some(""));
    assert!(!String::from_utf8_lossy(&bytes).contains("进天台山卡住"));
}

#[test]
fn feedback_list_joins_the_reports_with_the_triage() {
    // Act
    let bytes = encode_feedback(&sample_inbox(), &sample_triage());
    // Assert
    assert!(flatbuffers::buffer_has_identifier(&bytes, FEEDBACK_LIST_IDENTIFIER, false));
    let list = flatbuffers::root::<fb::FeedbackList>(&bytes).unwrap();
    let items = list.items().unwrap();
    assert_eq!((list.version(), list.total(), items.len()), (7, 3, 3));
    let (first, last) = (items.get(0), items.get(2));
    assert_eq!((first.source(), first.id(), first.state(), first.changed_ms()), (Some("game"), 3, fb::FeedbackState::New, -1));
    assert_eq!((first.text(), first.level(), first.x()), (Some("骑乘时点背包\n画面会黑一下"), 60, 4521));
    assert_eq!((last.state(), last.note()), (fb::FeedbackState::Fixed, Some("3.0.3 修了")));
}
