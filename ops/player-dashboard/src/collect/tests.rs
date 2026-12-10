use std::sync::Mutex;

use super::*;

/// Answers every command with the next canned output and records it.
struct Fake {
    outputs: Mutex<Vec<String>>,
    sent: Mutex<Vec<String>>,
}

impl Fake {
    fn new(outputs: &[&str]) -> Fake {
        Fake { outputs: Mutex::new(outputs.iter().rev().map(|s| s.to_string()).collect()), sent: Mutex::new(vec![]) }
    }
    fn sent(&self) -> Vec<String> {
        self.sent.lock().unwrap().clone()
    }
}

impl Remote for Fake {
    async fn run(&self, command: &str) -> Result<String> {
        self.sent.lock().unwrap().push(command.to_string());
        Ok(self.outputs.lock().unwrap().pop().unwrap_or_default())
    }
}

fn journal(lines: &[&str], cursor: &str) -> String {
    let mut text: Vec<String> = lines.iter().map(|l| format!("2026-12-07T10:00:00Z  INFO xlqy3_server::ws: {l}")).collect();
    text.push(format!("-- cursor: {cursor}"));
    text.join("\n")
}

fn store() -> Mutex<Store> {
    Mutex::new(Store::in_memory().unwrap())
}

#[tokio::test]
async fn ingest_stores_each_event_once_and_resumes_from_the_cursor() {
    // Arrange
    let output = journal(&["[ws] '甲' in '杭州城'", "[ws] '甲' saved"], "s=1;i=2");
    let fake = Fake::new(&[&output, &output]);
    let store = store();
    ingest(&store, &fake, "live", "xlqy-server", 1, Some("2026-12-07 00:00:00 UTC"), None).await.unwrap();
    // Act
    let added = ingest(&store, &fake, "live", "xlqy-server", 2, None, None).await.unwrap();
    // Assert
    assert_eq!(added, 0);
    assert_eq!(store.lock().unwrap().events().unwrap().len(), 2);
    assert!(fake.sent()[1].contains("'--after-cursor=s=1;i=2'"), "{}", fake.sent()[1]);
    assert_eq!(store.lock().unwrap().cursor("live").unwrap().as_deref(), Some("s=1;i=2"));
}

#[tokio::test]
async fn bounded_backfill_keeps_the_live_cursor() {
    // Arrange
    let fake = Fake::new(&[&journal(&["[ws] '甲' in '杭州城'"], "s=old")]);
    let store = store();
    store.lock().unwrap().set_cursor("live", "s=live", 1).unwrap();
    // Act
    ingest(&store, &fake, "live", "xlqy-server", 2, Some("2026-12-01 UTC"), Some("2026-12-02 UTC")).await.unwrap();
    // Assert
    assert_eq!(store.lock().unwrap().cursor("live").unwrap().as_deref(), Some("s=live"));
    assert_eq!(store.lock().unwrap().events().unwrap().len(), 1);
}

#[tokio::test]
async fn first_live_run_needs_a_start_time() {
    // Arrange
    let fake = Fake::new(&[]);
    // Act
    let result = ingest(&store(), &fake, "live", "xlqy-server", 1, None, None).await;
    // Assert
    assert!(result.is_err());
    assert!(fake.sent().is_empty());
}

#[test]
fn journal_command_quotes_a_cursor_with_shell_characters() {
    // Act
    let command = journal_command("xlqy-server", Some("s=a;b'c"), None, None);
    // Assert
    assert!(command.starts_with("'journalctl' '-u' 'xlqy-server'"), "{command}");
    assert!(command.contains(r"'--after-cursor=s=a;b'\''c'"), "{command}");
    assert!(command.ends_with("|| true"), "{command}");
}


// ---- save poll: the SQL runs on a real SQLite file shaped like the save ----

/// Splits a command line made by `sh_quote` back into words.
fn sh_words(command: &str) -> Vec<String> {
    let (mut words, mut word, mut quoted, mut started) = (Vec::new(), String::new(), false, false);
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                quoted = !quoted;
                started = true;
            }
            '\\' if !quoted => {
                word.extend(chars.next());
                started = true;
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}

/// Runs `[setpriv --reuid <owner> --regid <owner> --init-groups --] sqlite3 -readonly -ascii -noheader -cmd
/// '.timeout <ms>' <path> <sql>` against an in-memory database, printing rows
/// the way `sqlite3 -ascii` does.
struct LocalSave {
    db: Mutex<rusqlite::Connection>,
    sent: Mutex<Vec<String>>,
}

impl Remote for LocalSave {
    async fn run(&self, command: &str) -> Result<String> {
        self.sent.lock().unwrap().push(command.to_string());
        let mut words = sh_words(command);
        if words[0] == "setpriv" {
            assert_eq!(words[..7], ["setpriv", "--reuid", "xlqy", "--regid", "xlqy", "--init-groups", "--"], "{command}");
            words.drain(..7);
        }
        assert_eq!(words[..6], ["sqlite3", "-readonly", "-ascii", "-noheader", "-cmd", ".timeout 5000"], "{command}");
        assert_eq!(words.len(), 8, "{command}");
        let db = self.db.lock().unwrap();
        let mut out = String::new();
        use rusqlite::fallible_iterator::FallibleIterator;
        let mut batch = rusqlite::Batch::new(&db, &words[7]);
        while let Some(mut statement) = batch.next()? {
            let columns = statement.column_count();
            let mut rows = statement.query([])?;
            while let Some(row) = rows.next()? {
                let fields: Vec<String> = (0..columns)
                    .map(|i| match row.get_ref(i).unwrap() {
                        rusqlite::types::ValueRef::Null => String::new(),
                        rusqlite::types::ValueRef::Integer(v) => v.to_string(),
                        rusqlite::types::ValueRef::Real(v) => v.to_string(),
                        rusqlite::types::ValueRef::Text(v) | rusqlite::types::ValueRef::Blob(v) => {
                            String::from_utf8_lossy(v).into_owned()
                        }
                    })
                    .collect();
                out.push_str(&fields.join("\u{1f}"));
                out.push('\u{1e}');
            }
        }
        Ok(out)
    }
}

fn log_entry_json(seq: i64, kind: &str, subject: &str, qty: i64) -> String {
    format!(r#"{{"seq":{seq},"at":{},"cat":"Combat","kind":"{kind}","subj":"{subject}","map":"杭州城","qty":{qty}}}"#, 1_765_000_000_000 + seq)
}

fn save_json(level: i64, version: i64, last_seq: i64, entries: &[String]) -> String {
    format!(
        r#"{{"saved_at_unix_ms":1765000000000,"player":{{"level":{level},"profession":"Taoist","asc_class":"Fourth","online_time_secs":3600,"map":"杭州城","x":10139,"y":10265,"gold":474441,"exp":920000,"on_sale":false,"guild_name":"","password":"never-read","event_log":{{"schema_version":{version},"last_seq":{last_seq},"entries":[{}]}}}}}}"#,
        entries.join(",")
    )
}

/// The same character as `save_json`, in the `kit-save` component layout
/// the server writes since version 12 (the log in its own component).
fn component_save_json(level: i64, version: i64, last_seq: i64, entries: &[String]) -> String {
    format!(
        r#"{{"format":"xlqy3-player","envelope":1,"saved_at_unix_ms":1765000000000,"components":{{"character":{{"v":1,"data":{{"level":{level},"profession":"Taoist","asc_class":"Fourth","online_time_secs":3600,"map":"杭州城","x":10139,"y":10265,"gold":474441,"exp":920000,"on_sale":false,"guild_name":"","password":"never-read"}}}},"event_log":{{"v":1,"data":{{"event_log":{{"schema_version":{version},"last_seq":{last_seq},"entries":[{}]}}}}}}}}}}"#,
        entries.join(",")
    )
}

/// The save as the dashboard reads it in production: as the server's account.
fn srv_save() -> Save {
    Save { path: "/srv/save.sqlite3".into(), owner: Some("xlqy".into()) }
}

fn local_save() -> LocalSave {
    let db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch(
        "CREATE TABLE characters (account TEXT NOT NULL, name TEXT NOT NULL, data TEXT NOT NULL, \
         revision INTEGER NOT NULL, deleted INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (account, name)); \
         CREATE TABLE accounts (account TEXT PRIMARY KEY, password TEXT);
         INSERT INTO accounts VALUES ('acct-a', 'secret'), ('acct-b', 'secret');",
    )
    .unwrap();
    let kills = [log_entry_json(1, "Kill", "小妖", 120), log_entry_json(2, "Kill", "小妖", 130)];
    db.execute(
        "INSERT INTO characters VALUES ('acct-a', '甲侠客', ?, 7, 0), ('acct-b', 'O''Brien', ?, 3, 0)",
        [save_json(120, 1, 2, &kills), save_json(5, 1, 0, &[])],
    )
    .unwrap();
    LocalSave { db: Mutex::new(db), sent: Mutex::new(vec![]) }
}

#[tokio::test]
async fn poll_reads_every_character_and_entry_the_first_time() {
    // Arrange
    let save = local_save();
    let store = store();
    // Act
    let applied = poll(&store, &save, &srv_save(), false).await.unwrap();
    // Assert
    assert_eq!((applied.characters, applied.entries), (2, 2));
    let store = store.lock().unwrap();
    let first = store.character("acct-a", "甲侠客").unwrap().unwrap();
    assert_eq!((first.level, first.revision, first.log_seq, first.x), (Some(120), 7, 2, Some(10139)));
    assert_eq!(store.character("acct-b", "O'Brien").unwrap().unwrap().level, Some(5));
    let entries = store.character_entries("acct-a", "甲侠客", 0, None, 10).unwrap();
    assert_eq!(entries.iter().map(|e| (e.seq, e.quantity)).collect::<Vec<_>>(), vec![(2, 130), (1, 120)]);
    assert_eq!(store.meta("accounts_total").unwrap().as_deref(), Some("2"));
}

#[tokio::test]
async fn poll_asks_only_for_changed_saves_and_new_entries() {
    // Arrange
    let save = local_save();
    let store = store();
    poll(&store, &save, &srv_save(), false).await.unwrap();
    let kills: Vec<String> = (1..=3).map(|seq| log_entry_json(seq, "Kill", "小妖", 100 + seq)).collect();
    save.db
        .lock()
        .unwrap()
        .execute("UPDATE characters SET data = ?, revision = 8 WHERE name = '甲侠客'", [save_json(121, 1, 3, &kills)])
        .unwrap();
    // Act
    let applied = poll(&store, &save, &srv_save(), false).await.unwrap();
    let unchanged = poll(&store, &save, &srv_save(), false).await.unwrap();
    // Assert
    assert_eq!((applied.characters, applied.entries), (1, 1));
    assert!(!unchanged.changed());
    let store = store.lock().unwrap();
    assert_eq!(store.character("acct-a", "甲侠客").unwrap().unwrap().level, Some(121));
    assert_eq!(store.character_entries("acct-a", "甲侠客", 0, None, 10).unwrap().len(), 3);
    assert_eq!(store.state_points("acct-a", "甲侠客", 0).unwrap().len(), 1, "same save time, one point");
}

#[tokio::test]
async fn poll_never_selects_the_password_and_reads_the_save_read_only() {
    // Arrange
    let save = local_save();
    // Act
    poll(&store(), &save, &srv_save(), true).await.unwrap();
    // Assert
    let sent = save.sent.lock().unwrap();
    assert!(sent.iter().all(|c| c.starts_with("setpriv --reuid 'xlqy' --regid 'xlqy' --init-groups -- sqlite3 -readonly ") && !c.contains("password")), "{sent:?}");
}

#[test]
fn poll_command_reads_as_the_save_owner_and_waits_for_locks() {
    // Arrange
    let save = srv_save();
    // Act
    let command = poll_command(&save, &[], false);
    // Assert
    assert!(command.starts_with("setpriv --reuid 'xlqy' --regid 'xlqy' --init-groups -- sqlite3 -readonly -ascii -noheader -cmd '.timeout 5000' '/srv/save.sqlite3' "), "{command}");
}

#[test]
fn poll_command_without_an_owner_runs_sqlite3_as_the_login() {
    // Arrange
    let save = Save { path: "/srv/save.sqlite3".into(), owner: None };
    // Act
    let command = poll_command(&save, &[], false);
    // Assert
    assert!(command.starts_with("sqlite3 -readonly -ascii -noheader -cmd '.timeout 5000' "), "{command}");
}

#[tokio::test]
async fn poll_rereads_a_log_whose_sequence_went_back() {
    // Arrange
    let save = local_save();
    let store = store();
    poll(&store, &save, &srv_save(), false).await.unwrap();
    let fresh = [r#"{"seq":1,"at":1765000999999,"cat":"Level","kind":"PlayerLevelUp","to":2}"#.to_string()];
    save.db
        .lock()
        .unwrap()
        .execute("UPDATE characters SET data = ?, revision = 9 WHERE name = '甲侠客'", [save_json(1, 1, 1, &fresh)])
        .unwrap();
    // Act
    let applied = poll(&store, &save, &srv_save(), false).await.unwrap();
    // Assert
    assert_eq!(applied.entries, 1, "a restarted log is read from its start");
    assert_eq!(store.lock().unwrap().character("acct-a", "甲侠客").unwrap().unwrap().log_seq, 1);
}

#[tokio::test]
async fn poll_reads_no_entry_of_an_unknown_log_version() {
    // Arrange
    let save = local_save();
    save.db
        .lock()
        .unwrap()
        .execute("UPDATE characters SET data = ? WHERE name = '甲侠客'", [save_json(120, 2, 2, &[log_entry_json(1, "Kill", "小妖", 1)])])
        .unwrap();
    let store = store();
    // Act
    let result = poll(&store, &save, &srv_save(), false).await;
    // Assert
    let error = format!("{:#}", result.unwrap_err());
    assert!(error.contains("unknown schema version") && error.contains("甲侠客"), "{error}");
    let store = store.lock().unwrap();
    assert!(store.character_entries("acct-a", "甲侠客", 0, None, 10).unwrap().is_empty());
    assert_eq!(store.character("acct-a", "甲侠客").unwrap().unwrap().log_seq, 0, "a newer reader copies it all");
}

#[tokio::test]
async fn full_poll_forgets_characters_the_save_no_longer_has() {
    // Arrange
    let save = local_save();
    let store = store();
    poll(&store, &save, &srv_save(), false).await.unwrap();
    save.db.lock().unwrap().execute("DELETE FROM characters WHERE account = 'acct-b'", []).unwrap();
    // Act
    let quick = poll(&store, &save, &srv_save(), false).await.unwrap();
    let full = poll(&store, &save, &srv_save(), true).await.unwrap();
    // Assert
    assert_eq!((quick.removed, full.removed), (0, 1));
    assert_eq!(store.lock().unwrap().characters().unwrap().len(), 1);
}

#[test]
fn malformed_poll_rows_are_rejected() {
    // Act
    let short = parse_poll("C\u{1f}acct\u{1f}name\u{1e}A\u{1f}1\u{1e}", false);
    let unknown = parse_poll("Z\u{1f}x\u{1e}A\u{1f}1\u{1e}", false);
    let no_count = parse_poll("", false);
    // Assert
    assert!(short.is_err() && unknown.is_err() && no_count.is_err());
}

// ---- live follow: journal export format --------------------------------------

fn binary_field(name: &str, value: &str) -> Vec<u8> {
    let mut out = format!("{name}\n").into_bytes();
    out.extend((value.len() as u64).to_le_bytes());
    out.extend(value.as_bytes());
    out.push(b'\n');
    out
}

#[tokio::test]
async fn export_reader_reads_text_and_binary_fields() {
    // Arrange
    let line = "\u{1b}[2m2026-12-08T22:35:09.691207Z\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m xlqy3_server::ws: [ws] '甲' in '杭州城'";
    let mut bytes = b"__CURSOR=s=1;i=1\n__REALTIME_TIMESTAMP=1\nMESSAGE=plain line\n\n".to_vec();
    bytes.extend(b"__CURSOR=s=1;i=2\n");
    bytes.extend(binary_field("MESSAGE", line));
    bytes.extend(b"\n");
    let mut reader = tokio::io::BufReader::new(&bytes[..]);
    // Act
    let first = next_record(&mut reader).await.unwrap().unwrap();
    let second = next_record(&mut reader).await.unwrap().unwrap();
    let end = next_record(&mut reader).await.unwrap();
    // Assert
    assert_eq!((first.cursor.as_deref(), first.message.as_deref()), (Some("s=1;i=1"), Some("plain line")));
    assert_eq!((second.cursor.as_deref(), second.message.as_deref()), (Some("s=1;i=2"), Some(line)));
    assert_eq!(end, None);
}

#[tokio::test]
async fn export_reader_rejects_a_truncated_binary_field() {
    // Arrange
    let mut bytes = binary_field("MESSAGE", "0123456789");
    bytes.truncate(bytes.len() - 4);
    let mut reader = tokio::io::BufReader::new(&bytes[..]);
    // Act
    let result = next_record(&mut reader).await;
    // Assert
    assert!(result.is_err());
}

#[test]
fn followed_lines_store_their_event_and_cursor() {
    // Arrange
    let store = store();
    let line = "2026-12-08T22:35:09.691207Z  INFO xlqy3_server::ws: [ws] '甲' in '杭州城'";
    let known = ExportRecord { cursor: Some("s=1;i=9".into()), message: Some(line.into()) };
    let other = ExportRecord { cursor: Some("s=1;i=10".into()), message: Some("unrelated".into()) };
    // Act
    let added = apply_record(&store, "live", &known, 1).unwrap();
    let again = apply_record(&store, "live", &known, 2).unwrap();
    let skipped = apply_record(&store, "live", &other, 3).unwrap();
    // Assert
    assert_eq!((added, again, skipped), (true, false, false));
    let store = store.lock().unwrap();
    assert_eq!(store.events().unwrap().len(), 1);
    assert_eq!(store.cursor("live").unwrap().as_deref(), Some("s=1;i=10"));
}

#[test]
fn follow_command_resumes_after_the_cursor_and_filters_on_the_host() {
    // Act
    let command = follow_command("xlqy-server", "s=a;b'c");
    // Assert
    let words = sh_words(&command);
    assert_eq!(words[..4], ["exec", "journalctl", "-u", "xlqy-server"]);
    assert!(words.contains(&"-f".to_string()) && words.contains(&"export".to_string()));
    assert!(words.contains(&"--after-cursor=s=a;b'c".to_string()), "{command}");
    assert!(words.contains(&format!("--grep={REMOTE_GREP}")), "{command}");
}

#[test]
fn followed_presence_lines_are_stored_and_chat_ignored() {
    // Arrange
    let store = store();
    let presence = r#"2026-12-08T22:35:09.691207Z  INFO xlqy3_server::activity_log: [act] "甲" presence map="杭州城" x=1 y=2 level=3 life=4/5 mana=6/7 dead=0 cmds="Move:1""#;
    let chat = r#"2026-12-08T22:35:10.000000Z  INFO xlqy3_server::activity_log: [act] "甲" chat channel=0 to="" muted=0 text="大家好""#;
    let record = |cursor: &str, message: &str| ExportRecord { cursor: Some(cursor.into()), message: Some(message.into()) };
    // Act
    let first = apply_record(&store, "live", &record("s=1", presence), 1).unwrap();
    let again = apply_record(&store, "live", &record("s=1", presence), 2).unwrap();
    let said = apply_record(&store, "live", &record("s=2", chat), 3).unwrap();
    // Assert
    assert!(first && !again);
    assert!(!said, "a chat line from an older server is ignored");
    let store = store.lock().unwrap();
    assert_eq!(store.presence_since(0).unwrap()[0].commands, "Move:1");
    assert_eq!(store.cursor("live").unwrap().as_deref(), Some("s=2"));
}

#[tokio::test]
async fn poll_reads_a_component_save_like_a_flat_one() {
    // Arrange
    let save = local_save();
    let kills = [log_entry_json(1, "Kill", "小妖", 120), log_entry_json(2, "Kill", "小妖", 130)];
    save.db
        .lock()
        .unwrap()
        .execute("UPDATE characters SET data = ? WHERE name = '甲侠客'", [component_save_json(120, 1, 2, &kills)])
        .unwrap();
    let store = store();
    // Act
    let applied = poll(&store, &save, &srv_save(), false).await.unwrap();
    // Assert
    assert_eq!((applied.characters, applied.entries), (2, 2));
    let store = store.lock().unwrap();
    let first = store.character("acct-a", "甲侠客").unwrap().unwrap();
    assert_eq!((first.level, first.log_seq, first.x), (Some(120), 2, Some(10139)));
    let entries = store.character_entries("acct-a", "甲侠客", 0, None, 10).unwrap();
    assert_eq!(entries.iter().map(|e| (e.seq, e.quantity)).collect::<Vec<_>>(), vec![(2, 130), (1, 120)]);
}
