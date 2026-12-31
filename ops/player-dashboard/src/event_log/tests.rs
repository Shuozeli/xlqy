use rusqlite::{params, Connection, OpenFlags};

use super::*;
use crate::collect::tests::{print_ascii, sh_words};
use crate::store::{Character, Poll};

const NOW: i64 = 1_765_000_000_000;

/// The table as the game server makes it, taken from its own source.
fn server_schema() -> &'static str {
    let source = include_str!("../../../../server/crates/server/src/player_log/store.rs");
    let start = source.split_once("const SCHEMA_SQL: &str = \"").expect("the server's schema moved").1;
    start.split_once("\";").unwrap().0
}

/// The variants of a numbered enum of the server's shared crate.
fn server_enum(name: &str) -> Vec<(i64, &'static str)> {
    let source = include_str!("../../../../server/crates/shared/src/player_log/model.rs");
    let body = source.split_once(&format!("pub enum {name} {{")).expect("the server's enum moved").1;
    body.split_once('}')
        .unwrap()
        .0
        .lines()
        .map(|line| line.split("//").next().unwrap().trim())
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let (name, number) = line.trim_end_matches(',').split_once(" = ").expect("a variant without its number");
            (number.parse().unwrap(), name)
        })
        .collect()
}

const AS_XLQY: [&str; 7] = ["setpriv", "--reuid", "xlqy", "--regid", "xlqy", "--init-groups", "--"];

/// A game host on which somebody plays: a real file with its writer open. It
/// runs `f=<uri>; <as owner> test -e <file> && f=<uri>; <as owner> sqlite3
/// -readonly ... "$f" <sql>`.
struct Host {
    dir: tempfile::TempDir,
    server: Mutex<Connection>,
    sent: Mutex<Vec<String>>,
}

impl Host {
    fn new() -> Host {
        let dir = tempfile::tempdir().unwrap();
        let server = Connection::open(dir.path().join("save.event_log.sqlite3")).unwrap();
        server.pragma_update(None, "journal_mode", "WAL").unwrap();
        server.execute_batch(server_schema()).unwrap();
        Host { dir, server: Mutex::new(server), sent: Mutex::default() }
    }

    fn save(&self) -> Save {
        Save { path: self.dir.path().join("save.sqlite3").to_string_lossy().into_owned(), owner: Some("xlqy".into()) }
    }

    fn sql(&self, sql: &str) {
        self.server.lock().unwrap().execute_batch(sql).unwrap();
    }

    /// Writes one kill per sequence, `NOW + seq` being its time.
    fn kills(&self, character: &str, seqs: std::ops::RangeInclusive<i64>) {
        let mut server = self.server.lock().unwrap();
        let tx = server.transaction().unwrap();
        for seq in seqs {
            tx.execute(
                "INSERT INTO player_event_log (character_name, seq, at_ms, cat, kind, subject, place, quantity) \
                 VALUES (?, ?, ?, 1, 1, '小妖', '杭州城', 12)",
                params![character, seq, NOW + seq],
            )
            .unwrap();
        }
        tx.commit().unwrap();
    }

    fn files(&self) -> Vec<String> {
        let names = std::fs::read_dir(self.dir.path()).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into_owned());
        let mut names: Vec<String> = names.collect();
        names.sort();
        names
    }

    fn sent(&self) -> usize {
        self.sent.lock().unwrap().len()
    }
}

impl Remote for Host {
    async fn run(&self, command: &str) -> Result<String> {
        self.sent.lock().unwrap().push(command.to_string());
        let words = sh_words(command);
        assert_eq!(words.len(), 28, "{command}");
        assert!(words[1..8] == AS_XLQY && words[13..20] == AS_XLQY, "{command}");
        assert_eq!([&words[8], &words[9], &words[11]], ["test", "-e", "&&"], "{command}");
        assert_eq!(words[20..26], ["sqlite3", "-readonly", "-ascii", "-noheader", "-cmd", ".timeout 5000"], "{command}");
        assert_eq!(words[26], "\"$f\"", "{command}");
        let set = if Path::new(&words[10]).exists() { &words[12] } else { &words[0] };
        let file = set.strip_prefix("f=").unwrap().strip_suffix(';').unwrap();
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI;
        print_ascii(&Connection::open_with_flags(file, flags)?, &words[27])
    }
}

fn character(account: &str, name: &str) -> Character {
    Character { account: account.into(), name: name.into(), saved_at_ms: Some(NOW), ..Character::default() }
}

fn has(store: &Mutex<Store>, characters: Vec<Character>) {
    let poll = Poll { full: true, characters, accounts_total: Some(1) };
    store.lock().unwrap().apply_poll(&poll).unwrap();
}

fn store_with(characters: Vec<Character>) -> Mutex<Store> {
    let store = Mutex::new(Store::in_memory().unwrap());
    has(&store, characters);
    store
}

async fn read_full(store: &Mutex<Store>, host: &Host) -> Result<LogRead> {
    read(store, host, &host.save(), true, NOW).await
}

fn stored(store: &Mutex<Store>, account: &str, name: &str) -> Vec<LogEntry> {
    let mut entries = store.lock().unwrap().character_entries(account, name, 0, None, 100_000).unwrap();
    entries.reverse();
    entries
}

fn seqs(entries: &[LogEntry]) -> Vec<i64> {
    entries.iter().map(|e| e.seq).collect()
}

// ---- the server's side ---------------------------------------------------------

#[test]
fn every_kind_and_category_of_the_server_has_a_name_here() {
    // Act
    let kinds: Vec<_> = server_enum("PlayerLogKind").into_iter().filter(|k| k.1 != "Unknown").collect();
    let categories: Vec<_> = server_enum("PlayerLogCategory").into_iter().filter(|c| c.1 != "All").collect();
    // Assert
    assert_eq!(kinds, KINDS, "name a new kind in KINDS and word it in logbook::text");
    assert_eq!(categories, CATEGORIES, "name a new category in CATEGORIES and in web/src/format.ts");
}

#[test]
fn every_named_kind_has_a_line_and_every_category_a_label() {
    // Arrange
    let page = include_str!("../../web/src/format.ts");
    // Act
    let unworded: Vec<&str> = KINDS
        .iter()
        .map(|(_, name)| *name)
        .filter(|name| crate::logbook::text(&LogEntry { kind: name.to_string(), ..LogEntry::default() }).contains(name))
        .collect();
    let unlabelled: Vec<&str> =
        CATEGORIES.iter().map(|(_, name)| *name).filter(|name| !page.contains(&format!("  {name}: {{ label: "))).collect();
    // Assert
    assert!(unworded.is_empty() && unlabelled.is_empty(), "{unworded:?} {unlabelled:?}");
}

#[test]
fn the_log_is_beside_the_save_under_its_name() {
    // Act
    let paths = ["/srv/save.sqlite3", "/srv/game.v3.sqlite3", "/srv/save"].map(beside_the_save);
    // Assert
    assert_eq!(paths, ["/srv/save.event_log.sqlite3", "/srv/game.v3.event_log.sqlite3", "/srv/save.event_log.sqlite3"]);
}

// ---- reading -------------------------------------------------------------------

#[tokio::test]
async fn an_entry_arrives_with_everything_the_server_wrote() {
    // Arrange
    let host = Host::new();
    host.sql(&format!(
        "INSERT INTO player_event_log VALUES ('甲''侠\"客', 3, {NOW}, 5, 5, '回城符', 'item-1', '乙', '杭州城', 2, 50, -50, 2, 7);"
    ));
    let store = store_with(vec![character("acct-a", "甲'侠\"客")]);
    // Act
    let done = read_full(&store, &host).await.unwrap();
    // Assert
    let want = LogEntry {
        account: "acct-a".into(),
        character: "甲'侠\"客".into(),
        seq: 3,
        at_ms: NOW,
        category: "Trade".into(),
        kind: "ShopBuy".into(),
        subject: "回城符".into(),
        subject_id: "item-1".into(),
        counterpart: "乙".into(),
        place: "杭州城".into(),
        quantity: 2,
        amount: 50,
        gold_delta: -50,
        before: 2,
        after: 7,
    };
    assert_eq!(done, LogRead { entries: 1, more: false });
    assert_eq!(stored(&store, "acct-a", "甲'侠\"客"), [want]);
}

#[tokio::test]
async fn the_next_read_brings_only_what_is_new() {
    // Arrange
    let host = Host::new();
    host.kills("甲", 1..=3);
    let store = store_with(vec![character("acct-a", "甲"), character("acct-b", "乙")]);
    read_full(&store, &host).await.unwrap();
    host.kills("甲", 4..=5);
    host.kills("乙", 1..=1);
    // Act
    let second = read_full(&store, &host).await.unwrap();
    let third = read_full(&store, &host).await.unwrap();
    let asked = host.sent.lock().unwrap()[2].clone();
    let answer = host.run(&asked).await.unwrap();
    // Assert
    assert_eq!((second.entries, third.entries), (3, 0));
    assert_eq!(seqs(&stored(&store, "acct-a", "甲")), [1, 2, 3, 4, 5]);
    assert_eq!(records(&answer).count(), 1, "the host sends no entry again: {answer}");
}

#[tokio::test]
async fn a_quick_read_leaves_out_who_was_not_seen_lately() {
    // Arrange
    let host = Host::new();
    host.kills("甲", 1..=1);
    host.kills("乙", 1..=1);
    let long_ago = Character { saved_at_ms: Some(NOW - 24 * 3_600_000), ..character("acct-b", "乙") };
    let store = store_with(vec![character("acct-a", "甲"), long_ago]);
    // Act
    let quick = read(&store, &host, &host.save(), false, NOW).await.unwrap();
    let full = read_full(&store, &host).await.unwrap();
    // Assert
    assert_eq!((quick.entries, full.entries), (1, 1));
    assert!(!host.sent.lock().unwrap()[0].contains('乙'));
}

#[tokio::test]
async fn a_long_log_comes_in_pages_and_a_read_that_stops_goes_on_later() {
    // Arrange
    let host = Host::new();
    let rows = (PAGE_ROWS * PAGES_PER_READ) as i64;
    host.kills("甲", 1..=rows - 10);
    host.kills("乙", 1..=30);
    let store = store_with(vec![character("acct-a", "甲"), character("acct-b", "乙")]);
    // Act
    let first = read_full(&store, &host).await.unwrap();
    let first_reads = host.sent();
    let second = read_full(&store, &host).await.unwrap();
    // Assert
    assert_eq!((first, first_reads), (LogRead { entries: rows as usize, more: true }, PAGES_PER_READ));
    assert_eq!(second, LogRead { entries: 20, more: false });
    assert_eq!(seqs(&stored(&store, "acct-a", "甲")), (1..=rows - 10).collect::<Vec<_>>());
    assert_eq!(seqs(&stored(&store, "acct-b", "乙")).len(), 30);
}

#[tokio::test]
async fn many_characters_are_asked_for_in_several_short_commands() {
    // Arrange
    let host = Host::new();
    let names: Vec<String> = (0..NAMES_PER_READ + 1).map(|i| format!("侠客一二三四{i:05}")).collect();
    host.kills(names.last().unwrap(), 1..=1);
    let store = store_with(names.iter().map(|n| character("acct-a", n)).collect());
    // Act
    let done = read_full(&store, &host).await.unwrap();
    // Assert
    let longest = host.sent.lock().unwrap().iter().map(String::len).max().unwrap();
    assert_eq!((done.entries, host.sent()), (1, 2));
    assert!(longest < 64 * 1024, "{longest}");
}

#[test]
fn the_host_seeks_each_character_by_the_primary_key() {
    // Arrange
    let host = Host::new();
    let position = LogPosition { account: "acct-a".into(), character: "甲".into(), seq: 5, at_ms: NOW };
    let sql = read_sql(&[position.clone(), LogPosition { character: "乙".into(), ..position }]);
    // Act
    let server = host.server.lock().unwrap();
    let mut explain = server.prepare(&format!("EXPLAIN QUERY PLAN {}", sql.split_once(';').unwrap().0)).unwrap();
    let plan: Vec<String> = explain.query_map([], |r| r.get(3)).unwrap().collect::<Result<_, _>>().unwrap();
    // Assert
    let on_the_log: Vec<&String> = plan.iter().filter(|step| step.contains(" l") || step.contains(" o")).collect();
    assert!(plan.contains(&"SEARCH l USING PRIMARY KEY (character_name=? AND seq>?)".into()), "{plan:?}");
    assert!(plan.contains(&"SEARCH o USING PRIMARY KEY (character_name=? AND seq=?)".into()), "{plan:?}");
    assert!(!on_the_log.iter().any(|step| step.starts_with("SCAN l") || step.starts_with("SCAN o")), "{plan:?}");
    assert!(!plan.iter().any(|step| step.contains("TEMP B-TREE")), "nothing is sorted: {plan:?}");
}

// ---- names ---------------------------------------------------------------------

#[tokio::test]
async fn a_log_that_began_again_is_read_from_its_start() {
    // Arrange
    let host = Host::new();
    host.kills("甲", 1..=5);
    let store = store_with(vec![character("acct-a", "甲")]);
    read_full(&store, &host).await.unwrap();
    // The name was given up by a rename and taken again; by the next read its
    // new log is already longer than the old one.
    host.sql("DELETE FROM player_event_log;");
    host.kills("甲", 1..=8);
    host.sql("UPDATE player_event_log SET at_ms = at_ms + 1000;");
    // Act
    let done = read_full(&store, &host).await.unwrap();
    // Assert
    assert_eq!(done.entries, 8);
    assert_eq!(seqs(&stored(&store, "acct-a", "甲")), [1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 6, 7, 8]);
}

#[tokio::test]
async fn a_log_pruned_past_the_last_entry_held_goes_on_from_what_is_left() {
    // Arrange
    let host = Host::new();
    host.kills("甲", 1..=5);
    let store = store_with(vec![character("acct-a", "甲")]);
    read_full(&store, &host).await.unwrap();
    host.kills("甲", 6..=20);
    host.sql("DELETE FROM player_event_log WHERE seq <= 10;");
    // Act
    let done = read_full(&store, &host).await.unwrap();
    // Assert
    assert_eq!(done.entries, 10);
    assert_eq!(seqs(&stored(&store, "acct-a", "甲")).last(), Some(&20));
}

#[tokio::test]
async fn a_new_owner_of_a_name_does_not_get_the_entries_of_the_one_before() {
    // Arrange
    let host = Host::new();
    host.kills("甲", 1..=3);
    let store = store_with(vec![character("acct-a", "甲")]);
    read_full(&store, &host).await.unwrap();
    // The server goes on counting in the log of the name.
    host.kills("甲", 4..=5);
    has(&store, vec![Character { deleted: true, ..character("acct-a", "甲") }, character("acct-b", "甲")]);
    // Act
    read_full(&store, &host).await.unwrap();
    // Assert
    assert_eq!(seqs(&stored(&store, "acct-a", "甲")), [1, 2, 3]);
    assert_eq!(seqs(&stored(&store, "acct-b", "甲")), [4, 5]);
}

#[tokio::test]
async fn the_last_entries_of_a_deleted_character_are_still_its_own() {
    // Arrange
    let host = Host::new();
    host.kills("甲", 1..=2);
    let store = store_with(vec![Character { deleted: true, ..character("acct-a", "甲") }]);
    // Act
    read_full(&store, &host).await.unwrap();
    // Assert
    assert_eq!(seqs(&stored(&store, "acct-a", "甲")), [1, 2]);
}

// ---- what goes wrong -----------------------------------------------------------

#[tokio::test]
async fn an_unknown_kind_is_shown_as_unknown_and_the_rest_is_read() {
    // Arrange
    let host = Host::new();
    host.sql(&format!(
        "INSERT INTO player_event_log (character_name, seq, at_ms, cat, kind, subject) VALUES ('甲', 1, {NOW}, 99, 250, '玄铁剑');"
    ));
    host.kills("甲", 2..=2);
    let store = store_with(vec![character("acct-a", "甲")]);
    // Act
    read_full(&store, &host).await.unwrap();
    // Assert
    let entries = stored(&store, "acct-a", "甲");
    assert_eq!((entries[0].category.as_str(), crate::logbook::text(&entries[0]).as_str()), ("未知类别 99", "未知记录 250 玄铁剑"));
    assert_eq!(entries[1].kind, "Kill");
}

#[tokio::test]
async fn a_table_of_an_unknown_shape_is_an_error_and_nothing_is_stored() {
    // Arrange
    let changes = [
        ("ALTER TABLE player_event_log ADD COLUMN epoch INTEGER;", "unknown schema"),
        ("ALTER TABLE player_event_log RENAME COLUMN kind TO what;", "no such column"),
        ("DROP TABLE player_event_log;", "no such table"),
    ];
    let mut results = Vec::new();
    // Act
    for (change, _) in changes {
        let host = Host::new();
        host.kills("甲", 1..=1);
        host.sql(change);
        let store = store_with(vec![character("acct-a", "甲")]);
        let error = format!("{:#}", read_full(&store, &host).await.unwrap_err());
        results.push((error, stored(&store, "acct-a", "甲").len(), store.lock().unwrap().log_positions(i64::MIN).unwrap()[0].seq));
    }
    // Assert
    for ((error, entries, seq), (_, want)) in results.iter().zip(changes) {
        assert!(error.contains(want), "{want}: {error}");
        assert_eq!((*entries, *seq), (0, 0));
    }
}

#[tokio::test]
async fn a_missing_or_broken_file_is_an_error_and_the_reader_makes_no_file() {
    // Arrange
    let (missing, broken) = (Host::new(), Host::new());
    for host in [&missing, &broken] {
        *host.server.lock().unwrap() = Connection::open_in_memory().unwrap();
        for file in host.files() {
            std::fs::remove_file(host.dir.path().join(file)).unwrap();
        }
    }
    std::fs::write(broken.dir.path().join("save.event_log.sqlite3"), "not a database, only some words".repeat(50)).unwrap();
    let store = store_with(vec![character("acct-a", "甲")]);
    // Act
    let results = [read_full(&store, &missing).await, read_full(&store, &broken).await];
    // Assert
    assert!(results.iter().all(Result::is_err), "{results:?}");
    assert_eq!((missing.files(), broken.files()), (vec![], vec!["save.event_log.sqlite3".to_string()]));
}

#[tokio::test]
async fn a_file_nobody_has_open_is_read_and_no_file_is_made() {
    // Arrange
    let host = Host::new();
    host.kills("甲", 1..=2);
    *host.server.lock().unwrap() = Connection::open_in_memory().unwrap();
    let store = store_with(vec![character("acct-a", "甲")]);
    // Act
    let done = read_full(&store, &host).await.unwrap();
    // Assert
    assert_eq!(done.entries, 2);
    assert_eq!(host.files(), ["save.event_log.sqlite3"]);
}

#[tokio::test]
async fn the_file_of_a_server_that_was_killed_is_read_with_its_wal() {
    // Arrange
    let (host, killed) = (Host::new(), Host::new());
    host.kills("甲", 1..=2);
    *killed.server.lock().unwrap() = Connection::open_in_memory().unwrap();
    for file in host.files() {
        std::fs::copy(host.dir.path().join(&file), killed.dir.path().join(&file)).unwrap();
    }
    let store = store_with(vec![character("acct-a", "甲")]);
    let before = killed.files();
    // Act
    let done = read_full(&store, &killed).await.unwrap();
    // Assert
    assert_eq!((done.entries, before.len()), (2, 3));
    assert_eq!(killed.files(), before);
}

#[test]
fn a_cut_or_mixed_up_answer_is_refused() {
    // Arrange
    let positions = [LogPosition { account: "acct-a".into(), character: "A".into(), seq: 0, at_ms: 0 }];
    let row = |name: &str, seq: i64| format!("E\u{1f}{name}\u{1f}{seq}\u{1f}1\u{1f}1\u{1f}1\u{1f}\u{1f}\u{1f}\u{1f}\u{1f}0\u{1f}0\u{1f}0\u{1f}0\u{1f}0\u{1e}");
    let end = format!("S\u{1f}{COLUMNS}\u{1e}");
    let answers = [
        format!("{}{end}", row("41", 1)),
        row("41", 1),
        format!("{}{}{end}", row("41", 2), row("41", 1)),
        format!("{}{end}", row("42", 1)),
        format!("E\u{1f}41\u{1e}{end}"),
    ];
    // Act
    let accepted = answers.map(|a| parse(&a, &positions).is_ok());
    // Assert
    assert_eq!(accepted, [true, false, false, false, false]);
}
