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

#[tokio::test]
async fn snapshot_reads_characters_read_only_without_password_columns() {
    // Arrange
    let row = ["acct-a", "甲", "0", "120", "Buddhist", "Fourth", "3600", "1765100000000", "杭州城"].join("\u{1f}");
    let fake = Fake::new(&[&format!("{row}\u{1e}"), "3\u{1e}"]);
    let store = store();
    // Act
    let count = snapshot(&store, &fake, "/srv/save.sqlite3", 5).await.unwrap();
    // Assert
    assert_eq!(count, 1);
    assert!(fake.sent().iter().all(|c| c.contains("-readonly") && !c.contains("password")));
    let store = store.lock().unwrap();
    assert_eq!(store.characters().unwrap()[0].level, Some(120));
    assert_eq!(store.meta("accounts_total").unwrap().as_deref(), Some("3"));
}

#[test]
fn malformed_character_rows_are_rejected() {
    // Act
    let result = parse_characters("acct\u{1f}name\u{1e}");
    // Assert
    assert!(result.is_err());
}
