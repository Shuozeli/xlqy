use rusqlite::{params, Connection, OpenFlags};

use super::*;
use crate::collect::tests::{print_ascii, sh_words};

/// The table as the game server makes it, taken from its own source.
fn server_schema() -> &'static str {
    let source = include_str!("../../../../server/crates/server/src/feedback/store.rs");
    let start = source.split_once("const SCHEMA: &str = \"").expect("the server's schema moved").1;
    start.split_once("\";").unwrap().0
}

/// A game host with a folder: it runs `<as owner> test ! -s <path> || <as
/// owner> sqlite3 -readonly ... <path> <sql>` on a real file.
struct Host {
    dir: tempfile::TempDir,
}

impl Host {
    fn new() -> Host {
        Host { dir: tempfile::tempdir().unwrap() }
    }

    fn path(&self) -> String {
        self.dir.path().join("feedback.sqlite3").to_string_lossy().into_owned()
    }

    fn write(&self, at_ms: i64, text: &str) {
        let db = Connection::open(self.path()).unwrap();
        db.execute_batch(server_schema()).unwrap();
        db.execute(
            "INSERT INTO feedback (at_ms, account, character, level, map, x, y, text, details) \
             VALUES (?, 'acct-a', '甲侠客', 60, '杭州城', 100, 200, ?, '3.0.2 | 60 fps')",
            params![at_ms, text],
        )
        .unwrap();
    }

    fn files(&self) -> usize {
        std::fs::read_dir(self.dir.path()).unwrap().count()
    }
}

impl Remote for Host {
    async fn run(&self, command: &str) -> Result<String> {
        let words = sh_words(command);
        let both: Vec<&[String]> = words.split(|w| w == "||").collect();
        assert_eq!(both.len(), 2, "{command}");
        for half in &both {
            assert_eq!(half[..7], ["setpriv", "--reuid", "xlqy", "--regid", "xlqy", "--init-groups", "--"], "{command}");
        }
        let (test, sqlite) = (&both[0][7..], &both[1][7..]);
        assert_eq!(test[..3], ["test", "!", "-s"], "{command}");
        if std::fs::metadata(&test[3]).map_or(0, |m| m.len()) == 0 {
            return Ok(String::new());
        }
        assert_eq!(sqlite[..6], ["sqlite3", "-readonly", "-ascii", "-noheader", "-cmd", ".timeout 5000"], "{command}");
        let db = Connection::open_with_flags(&sqlite[6], OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        print_ascii(&db, &sqlite[7])
    }
}

async fn read_after(host: &Host, after: i64) -> Result<Option<Read>> {
    read(host, Some("xlqy"), &host.path(), after).await
}

fn report(id: i64) -> Report {
    Report {
        source: GAME,
        id,
        at_ms: 1000 + id,
        account: "acct-a".into(),
        character: "甲侠客".into(),
        level: 60,
        map: "杭州城".into(),
        x: 100,
        y: 200,
        text: format!("第 {id} 条"),
        details: String::new(),
    }
}

fn found(ids: &[i64], total: i64) -> Result<Option<Read>> {
    Ok(Some(Read { reports: ids.iter().map(|&id| report(id)).collect(), total }))
}

fn ids(inbox: &Inbox) -> Vec<i64> {
    inbox.reports.iter().map(|r| r.id).collect()
}

#[tokio::test]
async fn a_report_arrives_with_everything_the_server_kept() {
    // Arrange
    let host = Host::new();
    host.write(1_765_000_000_000, "卡住了");
    // Act
    let read = read_after(&host, 0).await.unwrap().unwrap();
    // Assert
    let want = Report {
        source: GAME,
        id: 1,
        at_ms: 1_765_000_000_000,
        account: "acct-a".into(),
        character: "甲侠客".into(),
        level: 60,
        map: "杭州城".into(),
        x: 100,
        y: 200,
        text: "卡住了".into(),
        details: "3.0.2 | 60 fps".into(),
    };
    assert_eq!(read, Read { reports: vec![want], total: 1 });
}

#[tokio::test]
async fn odd_text_arrives_unchanged() {
    // Arrange
    let texts = [
        "第一行\n第二行\r\n\t缩进",
        "'; DROP TABLE feedback; -- \"quoted\" `$(id)` \\n",
        "separators \u{1f} \u{1e} | , end",
        "controls \u{0}\u{1}\u{7}\u{1b}[31m\u{7f}",
        "<img src=x onerror=alert(1)> \u{202e}abc 🐉",
    ];
    let host = Host::new();
    for text in texts {
        host.write(1, text);
    }
    // Act
    let read = read_after(&host, 0).await.unwrap().unwrap();
    // Assert
    let got: Vec<&str> = read.reports.iter().rev().map(|r| r.text.as_str()).collect();
    assert_eq!(got, texts);
}

#[tokio::test]
async fn only_newer_reports_are_read_newest_first() {
    // Arrange
    let host = Host::new();
    for n in 1..=4 {
        host.write(n, "x");
    }
    // Act
    let read = read_after(&host, 2).await.unwrap().unwrap();
    // Assert
    assert_eq!(read.reports.iter().map(|r| r.id).collect::<Vec<_>>(), [4, 3]);
    assert_eq!(read.total, 4);
}

#[tokio::test]
async fn a_missing_or_empty_file_is_not_an_error_and_is_not_made() {
    // Arrange
    let missing = Host::new();
    let empty = Host::new();
    std::fs::write(empty.path(), "").unwrap();
    // Act
    let (a, b) = (read_after(&missing, 0).await.unwrap(), read_after(&empty, 0).await.unwrap());
    // Assert
    assert_eq!((a, b), (None, None));
    assert_eq!((missing.files(), empty.files()), (0, 1));
}

#[test]
fn the_command_quotes_the_path_and_runs_as_the_login_without_an_owner() {
    // Act
    let command = read_command(None, "/srv/it's here/feedback.sqlite3", 7);
    // Assert
    let path = r"'/srv/it'\''s here/feedback.sqlite3'";
    let start = format!("test ! -s {path} || sqlite3 -readonly -ascii -noheader -cmd '.timeout 5000' {path} 'SELECT ");
    assert!(command.starts_with(&start), "{command}");
    assert!(command.contains("WHERE id > 7 "), "{command}");
}

#[test]
fn a_cut_or_strange_answer_is_an_error_that_quotes_no_player() {
    // Arrange
    let row = "F\u{1f}1\u{1f}2\u{1f}61\u{1f}61\u{1f}3\u{1f}61\u{1f}4\u{1f}5\u{1f}61\u{1f}61\u{1e}";
    let answers = [row.to_string(), "F\u{1f}1\u{1e}".into(), "secret words\u{1e}".into(), row.replace("61", "6x"), row.replace("61", "é")];
    // Act
    let errors = answers.map(|text| format!("{:#}", parse(&text).unwrap_err()));
    // Assert
    assert!(errors.iter().all(|e| e.contains("feedback") && !e.contains("secret")), "{errors:?}");
}

#[test]
fn the_file_is_looked_for_beside_the_save() {
    // Act
    let path = beside_the_save("/var/lib/xlqy/save.sqlite3");
    // Assert
    assert_eq!(path, "/var/lib/xlqy/feedback.sqlite3");
}

#[test]
fn new_reports_go_on_top_and_the_oldest_drop_out() {
    // Arrange
    let mut inbox = Inbox::default();
    let old: Vec<i64> = (1..=MAX_HELD as i64).rev().collect();
    inbox.apply(found(&old, 500), true, 1);
    // Act
    let changed = inbox.apply(found(&[502, 501], 502), false, 2);
    let again = inbox.apply(found(&[], 502), false, 3);
    // Assert
    assert_eq!((changed, again), (true, false));
    assert_eq!((ids(&inbox)[..3].to_vec(), inbox.reports.len()), (vec![502, 501, 500], MAX_HELD));
    assert_eq!((inbox.newest_id(), inbox.total), (502, 502));
}

#[test]
fn a_full_read_lets_go_of_reports_removed_on_the_host() {
    // Arrange
    let mut inbox = Inbox::default();
    inbox.apply(found(&[3, 2, 1], 3), true, 1);
    // Act
    let changed = inbox.apply(found(&[3], 1), true, 2);
    // Assert
    assert!(changed);
    assert_eq!(ids(&inbox), [3]);
}

#[test]
fn a_file_that_goes_away_empties_the_list() {
    // Arrange
    let mut inbox = Inbox::default();
    inbox.apply(found(&[1], 1), true, 1);
    // Act
    let changed = inbox.apply(Ok(None), false, 2);
    // Assert
    assert_eq!((changed, inbox.no_file, inbox.reports.len()), (true, true, 0));
}

#[test]
fn a_failed_read_is_told_once_and_keeps_the_list() {
    // Arrange
    let mut inbox = Inbox::default();
    inbox.apply(found(&[1], 1), true, 1);
    let before = inbox.version;
    // Act
    let failed = inbox.apply(Err(anyhow::anyhow!("no route")), false, 2);
    let still = inbox.apply(Err(anyhow::anyhow!("no route")), false, 3);
    let error = inbox.error.clone();
    let recovered = inbox.apply(found(&[], 1), false, 4);
    // Assert
    assert_eq!((failed, still, recovered), (true, false, true));
    assert_eq!((error.as_str(), inbox.error.as_str()), ("no route", ""));
    assert_eq!((ids(&inbox), inbox.read_ok_ms), (vec![1], Some(4)));
    assert!(inbox.version > before);
}

#[test]
fn the_version_also_grows_over_a_restart() {
    // Arrange
    let mut before = Inbox::default();
    (0..3).for_each(|_| before.changed(1_000));
    let mut restarted = Inbox::default();
    // Act
    restarted.changed(2_000);
    // Assert
    assert!(restarted.version > before.version);
}

#[test]
fn a_decision_belongs_to_the_report_it_was_made_for() {
    // Arrange
    let decided = Triage { report_ms: report(1).at_ms, state: State::Fixed, ..Triage::default() };
    let triage = HashMap::from([(1, decided)]);
    let another = Report { at_ms: 9_999, ..report(1) };
    // Act
    let (same, other) = (triage_of(&report(1), &triage), triage_of(&another, &triage));
    // Assert
    assert_eq!(same.map(|t| t.state), Some(State::Fixed));
    assert_eq!(other, None, "a new file counts from 1 again");
}
