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

fn poll(characters: Vec<Character>) -> Poll {
    Poll { characters, accounts_total: Some(1), ..Poll::default() }
}

#[test]
fn unchanged_characters_are_not_stored_again() {
    // Arrange
    let mut store = Store::in_memory().unwrap();
    let first = poll(vec![character(1, 5, 100)]);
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
    store.apply_poll(&poll(vec![character(1, 5, 100)])).unwrap();
    // Act
    store.apply_poll(&poll(vec![character(2, 5, 200)])).unwrap();
    store.apply_poll(&poll(vec![character(3, 6, 300)])).unwrap();
    // Assert
    let points: Vec<i64> = store.state_points("acct-a", "甲", 0).unwrap().iter().map(|p| p.at_ms).collect();
    assert_eq!(points, vec![100, 300]);
}

#[test]
fn entries_page_newest_first_and_filter_by_category() {
    // Arrange
    let mut store = Store::in_memory().unwrap();
    let entries = vec![entry(1, 10, "Combat"), entry(2, 20, "Drop"), entry(3, 30, "Combat"), entry(4, 40, "Combat")];
    store.add_log(&entries).unwrap();
    // Act
    let page = store.character_entries("acct-a", "甲", 0, Some("Combat"), 2).unwrap();
    let older = store.character_entries("acct-a", "甲", 30, Some("Combat"), 2).unwrap();
    let latest = store.latest_entries(1).unwrap();
    // Assert
    assert_eq!(page.iter().map(|e| e.seq).collect::<Vec<_>>(), vec![4, 3]);
    assert_eq!(older.iter().map(|e| e.seq).collect::<Vec<_>>(), vec![1]);
    assert_eq!(latest[0].seq, 4);
    assert_eq!(store.entries_since(25).unwrap().len(), 2);
}

#[test]
fn entries_of_a_log_that_began_again_are_the_newest() {
    // Arrange
    let mut store = Store::in_memory().unwrap();
    store.add_log(&[entry(500, 10, "Combat"), entry(501, 20, "Combat")]).unwrap();
    // Act
    let added = store.add_log(&[entry(1, 30, "Combat"), entry(2, 40, "Combat")]).unwrap();
    // Assert
    assert_eq!(added, 2);
    let seqs: Vec<i64> = store.character_entries("acct-a", "甲", 0, None, 10).unwrap().iter().map(|e| e.seq).collect();
    assert_eq!(seqs, [2, 1, 501, 500]);
}

#[test]
fn log_positions_are_those_of_the_characters_seen_lately() {
    // Arrange
    let mut store = Store::in_memory().unwrap();
    let named = |name: &str, saved: i64| Character { name: name.into(), ..character(1, 5, saved) };
    let characters = vec![named("甲", 100), named("乙", 10), named("丙", 10), named("丁", 10)];
    store.apply_poll(&poll(characters)).unwrap();
    store.add_log(&[entry(7, 100, "Combat")]).unwrap();
    let mut entered = Event::new(100, Kind::Enter);
    entered.character = "乙".into();
    store.add_events("live", &[entered]).unwrap();
    store.add_presence(&Presence { ts_ms: 100, character: "丙".into(), ..Presence::default() }).unwrap();
    // Act
    let lately = store.log_positions(100).unwrap();
    let every = store.log_positions(i64::MIN).unwrap();
    // Assert
    let names = |p: &[LogPosition]| p.iter().map(|p| p.character.clone()).collect::<Vec<_>>();
    assert_eq!((names(&lately), names(&every).len()), (vec!["丙".to_string(), "乙".into(), "甲".into()], 4));
    assert_eq!((lately[2].seq, lately[2].at_ms, lately[0].seq), (7, 100, 0));
}

#[test]
fn a_history_file_of_the_version_before_gets_the_positions_table_and_stays_readable_by_it() {
    // Arrange
    let store = Store::in_memory().unwrap();
    store.db.execute_batch("DROP TABLE log_positions;").unwrap();
    // Act
    let mut store = Store::init(store.db).unwrap();
    store.apply_poll(&poll(vec![character(1, 5, 100)])).unwrap();
    // Assert
    assert_eq!(store.log_positions(i64::MIN).unwrap().len(), 1);
    let old: (Option<i64>, i64) =
        store.db.query_row("SELECT log_version, log_seq FROM character_state", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(old, (None, 0), "the version before reads these two");
}

#[test]
fn reopening_an_old_history_file_drops_old_character_and_chat_tables_and_keeps_events() {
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
             INSERT INTO events VALUES ('live', 1, 'enter', '甲', '', '杭州城'); \
             CREATE TABLE chat (ts_ms INTEGER, character TEXT, text TEXT); INSERT INTO chat VALUES (1, '甲', 'hi');",
        )
        .unwrap();
    }
    // Act
    let store = Store::open(&path).unwrap();
    // Assert
    assert_eq!(store.events().unwrap().len(), 1);
    assert!(store.characters().unwrap().is_empty());
    let chat_tables: i64 = store.db.query_row("SELECT count(*) FROM sqlite_master WHERE name = 'chat'", [], |r| r.get(0)).unwrap();
    assert_eq!(chat_tables, 0, "chat is never kept on disk");
}

#[test]
fn old_presence_is_pruned() {
    // Arrange
    let mut store = Store::in_memory().unwrap();
    for ts_ms in [10, 20, 30] {
        store.add_presence(&Presence { ts_ms, character: "甲".into(), ..Presence::default() }).unwrap();
    }
    // Act
    let removed = store.prune_presence(25).unwrap();
    // Assert
    assert_eq!(removed, 2);
    assert_eq!(store.presence_since(0).unwrap().len(), 1);
}

#[test]
fn triage_survives_a_restart_and_nothing_else_of_the_report_is_stored() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("history.sqlite3");
    let triage = Triage { report_ms: 5, state: State::Fixed, note: "3.0.3 修了".into(), changed_ms: 9 };
    // Act
    Store::open(&file).unwrap().set_triage("game", 7, &Triage { note: "先前".into(), ..triage.clone() }).unwrap();
    Store::open(&file).unwrap().set_triage("game", 7, &triage).unwrap();
    // Assert
    let store = Store::open(&file).unwrap();
    assert_eq!(store.triage("game").unwrap(), HashMap::from([(7, triage)]));
    assert!(store.triage("other").unwrap().is_empty());
    let columns: String = store
        .db
        .query_row("SELECT group_concat(name) FROM pragma_table_info('feedback_triage')", [], |r| r.get(0))
        .unwrap();
    assert_eq!(columns, "source,id,report_ms,state,note,changed_ms");
}

#[test]
fn an_older_history_file_gets_the_triage_table_and_an_unknown_state_is_new() {
    // Arrange
    let store = Store::in_memory().unwrap();
    store.db.execute_batch("DROP TABLE feedback_triage;").unwrap();
    // Act
    let store = Store::init(store.db).unwrap();
    store.db.execute("INSERT INTO feedback_triage VALUES ('game', 1, 2, 'from_the_future', '', 3)", []).unwrap();
    // Assert
    assert_eq!(store.triage("game").unwrap()[&1].state, State::New);
}
