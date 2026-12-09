use super::*;

fn character(revision: i64, x: i64, saved: i64) -> Character {
    Character {
        account: "acct-a".into(),
        name: "甲".into(),
        revision,
        level: Some(10),
        map: "杭州城".into(),
        x: Some(x),
        y: Some(1),
        saved_at_ms: Some(saved),
        log_version: Some(1),
        ..Character::default()
    }
}

fn entry(seq: i64, at_ms: i64, category: &str) -> LogEntry {
    LogEntry {
        account: "acct-a".into(),
        character: "甲".into(),
        seq,
        at_ms,
        category: category.into(),
        kind: "Kill".into(),
        ..LogEntry::default()
    }
}

fn poll(characters: Vec<Character>, entries: Vec<LogEntry>) -> Poll {
    Poll { characters, entries, accounts_total: Some(1), ..Poll::default() }
}

#[test]
fn unchanged_characters_and_held_entries_are_not_stored_again() {
    // Arrange
    let mut store = Store::in_memory().unwrap();
    let first = poll(vec![character(1, 5, 100)], vec![entry(1, 100, "Combat")]);
    store.apply_poll(&first).unwrap();
    // Act
    let again = store.apply_poll(&first).unwrap();
    // Assert
    assert!(!again.changed());
    assert_eq!(store.known().unwrap()[0].revision, 1);
}

#[test]
fn a_state_point_is_kept_only_when_place_or_progress_changed() {
    // Arrange
    let mut store = Store::in_memory().unwrap();
    store.apply_poll(&poll(vec![character(1, 5, 100)], vec![])).unwrap();
    // Act
    store.apply_poll(&poll(vec![character(2, 5, 200)], vec![])).unwrap();
    store.apply_poll(&poll(vec![character(3, 6, 300)], vec![])).unwrap();
    // Assert
    let points: Vec<i64> = store.state_points("acct-a", "甲", 0).unwrap().iter().map(|p| p.at_ms).collect();
    assert_eq!(points, vec![100, 300]);
}

#[test]
fn entries_page_newest_first_and_filter_by_category() {
    // Arrange
    let mut store = Store::in_memory().unwrap();
    let entries = vec![entry(1, 10, "Combat"), entry(2, 20, "Drop"), entry(3, 30, "Combat"), entry(4, 40, "Combat")];
    store.apply_poll(&poll(vec![character(1, 5, 100)], entries)).unwrap();
    // Act
    let page = store.character_entries("acct-a", "甲", 0, Some("Combat"), 2).unwrap();
    let older = store.character_entries("acct-a", "甲", 3, Some("Combat"), 2).unwrap();
    let latest = store.latest_entries(1).unwrap();
    // Assert
    assert_eq!(page.iter().map(|e| e.seq).collect::<Vec<_>>(), vec![4, 3]);
    assert_eq!(older.iter().map(|e| e.seq).collect::<Vec<_>>(), vec![1]);
    assert_eq!(latest[0].seq, 4);
    assert_eq!(store.entries_since(25).unwrap().len(), 2);
}

#[test]
fn reopening_an_old_history_file_drops_the_old_character_table_and_keeps_events() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    {
        let db = Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE characters (account TEXT, name TEXT, deleted INTEGER, level INTEGER, profession TEXT, \
             asc_class TEXT, online_secs INTEGER, saved_at_ms INTEGER, map TEXT, PRIMARY KEY (account, name)); \
             INSERT INTO characters VALUES ('a', 'b', 0, 1, '', '', 0, 0, ''); \
             CREATE TABLE events (source TEXT NOT NULL, ts_ms INTEGER NOT NULL, kind TEXT NOT NULL, \
             character TEXT NOT NULL DEFAULT '', account TEXT NOT NULL DEFAULT '', detail TEXT NOT NULL DEFAULT '', \
             UNIQUE (source, ts_ms, kind, character, account, detail)); \
             INSERT INTO events VALUES ('live', 1, 'enter', '甲', '', '杭州城');",
        )
        .unwrap();
    }
    // Act
    let store = Store::open(&path).unwrap();
    // Assert
    assert_eq!(store.events().unwrap().len(), 1);
    assert!(store.characters().unwrap().is_empty());
}

#[test]
fn a_character_chat_holds_what_it_said_and_private_lines_to_it() {
    // Arrange
    let mut store = Store::in_memory().unwrap();
    let line = |ts_ms: i64, character: &str, channel: i64, to: &str| {
        Act::Chat(Chat { ts_ms, character: character.into(), channel, to: to.into(), text: format!("t{ts_ms}"), muted: false })
    };
    for act in [line(1, "甲", 0, ""), line(2, "乙", 5, "甲"), line(3, "乙", 0, ""), line(4, "乙", 3, "甲")] {
        store.add_act(&act).unwrap();
    }
    // Act
    let mine: Vec<i64> = store.chat(Some("甲"), 10).unwrap().iter().map(|c| c.ts_ms).collect();
    let all = store.chat(None, 2).unwrap();
    // Assert
    assert_eq!(mine, vec![2, 1], "team lines name no recipient");
    assert_eq!(all.iter().map(|c| c.ts_ms).collect::<Vec<_>>(), vec![4, 3]);
}

#[test]
fn old_presence_is_pruned() {
    // Arrange
    let mut store = Store::in_memory().unwrap();
    for ts_ms in [10, 20, 30] {
        store.add_act(&Act::Presence(Presence { ts_ms, character: "甲".into(), ..Presence::default() })).unwrap();
    }
    // Act
    let removed = store.prune_presence(25).unwrap();
    // Assert
    assert_eq!(removed, 2);
    assert_eq!(store.presence_since(0).unwrap().len(), 1);
}
