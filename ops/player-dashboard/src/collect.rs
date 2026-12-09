//! Read-only collection from the game host over SSH.
//!
//! Two remote commands, both read-only:
//!
//! * the server's journal, filtered to the lines `activity::parse_line` knows,
//!   resumed from the last journald cursor (or a `--since` time for the first
//!   run or a backfill);
//! * `sqlite3 -readonly -ascii` queries of the save's `characters` table and
//!   the account count. They never select password columns.
//!
//! `Remote` is a trait so tests never open a connection.

use std::future::Future;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use tokio::process::Command;

use crate::activity::{parse_line, Event, REMOTE_GREP};
use crate::store::{Character, Store};

const CURSOR_PREFIX: &str = "-- cursor: ";
/// `sqlite3 -ascii` separators: unit (field) and record.
const UNIT: char = '\u{1f}';
const RECORD: char = '\u{1e}';
const CHARACTERS_SQL: &str = "SELECT account, name, deleted, \
json_extract(data, '$.player.level'), json_extract(data, '$.player.profession'), \
json_extract(data, '$.player.asc_class'), json_extract(data, '$.player.online_time_secs'), \
json_extract(data, '$.saved_at_unix_ms'), json_extract(data, '$.player.map') FROM characters";
const ACCOUNTS_SQL: &str = "SELECT count(*) FROM accounts";

pub trait Remote: Sync {
    /// Runs one shell command line on the game host; returns its stdout.
    fn run(&self, command: &str) -> impl Future<Output = Result<String>> + Send;
}

/// `ssh <prefix...> '<command>'`, killed after `timeout`.
pub struct Ssh {
    pub prefix: Vec<String>,
    pub timeout: Duration,
}

impl Remote for Ssh {
    async fn run(&self, command: &str) -> Result<String> {
        let (program, args) = self.prefix.split_first().context("empty --ssh command")?;
        let child = Command::new(program)
            .args(args)
            .arg(command)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .with_context(|| format!("start {program}"))?;
        let output = tokio::time::timeout(self.timeout, child.wait_with_output())
            .await
            .with_context(|| format!("remote command took longer than {:?}", self.timeout))??;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            bail!("remote command failed ({}): {}", output.status, stderr.trim().chars().take(300).collect::<String>());
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

/// Quotes one word for a POSIX shell.
pub fn sh_quote(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// The remote journal pipeline. `grep` exits 1 when nothing matched, which is
/// not an error here.
pub fn journal_command(unit: &str, cursor: Option<&str>, since: Option<&str>, until: Option<&str>) -> String {
    let mut args = vec!["journalctl".to_string(), "-u".into(), unit.into(), "--utc".into(), "-o".into(), "cat".into()];
    args.extend(["--no-pager".into(), "--show-cursor".into()]);
    match (cursor, since) {
        (Some(cursor), _) => args.push(format!("--after-cursor={cursor}")),
        (None, Some(since)) => args.push(format!("--since={since}")),
        (None, None) => {}
    }
    if let Some(until) = until {
        args.push(format!("--until={until}"));
    }
    let quoted: Vec<String> = args.iter().map(|a| sh_quote(a)).collect();
    let pattern = format!("{REMOTE_GREP}|^{CURSOR_PREFIX}");
    format!("{} | grep -E {} || true", quoted.join(" "), sh_quote(&pattern))
}

pub fn split_journal(text: &str) -> (Vec<Event>, Option<String>) {
    let mut events = Vec::new();
    let mut cursor = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(CURSOR_PREFIX) {
            cursor = Some(rest.trim().to_string());
        } else if let Some(event) = parse_line(line) {
            events.push(event);
        }
    }
    (events, cursor)
}

/// Fetches new journal lines for `source`; returns the number of new events.
///
/// With `since` (a backfill) the saved cursor is ignored, and a bounded
/// backfill (`until`) never moves the cursor, so it cannot skip live lines.
pub async fn ingest(
    store: &Mutex<Store>,
    remote: &impl Remote,
    source: &str,
    unit: &str,
    now_ms: i64,
    since: Option<&str>,
    until: Option<&str>,
) -> Result<usize> {
    let cursor = match since {
        Some(_) => None,
        None => store.lock().unwrap().cursor(source)?,
    };
    if cursor.is_none() && since.is_none() {
        bail!("source {source:?} has no cursor yet: give --since for the first run");
    }
    let text = remote.run(&journal_command(unit, cursor.as_deref(), since, until)).await?;
    let (events, next_cursor) = split_journal(&text);
    let mut store = store.lock().unwrap();
    let added = store.add_events(source, &events)?;
    if let (Some(next), None) = (next_cursor, until) {
        store.set_cursor(source, &next, now_ms)?;
    }
    Ok(added)
}

/// Replaces the character snapshot from the live save (read-only).
pub async fn snapshot(store: &Mutex<Store>, remote: &impl Remote, save_path: &str, now_ms: i64) -> Result<usize> {
    let base = format!("sqlite3 -readonly -ascii -noheader {}", sh_quote(save_path));
    let rows = remote.run(&format!("{base} {}", sh_quote(CHARACTERS_SQL))).await?;
    let accounts = remote.run(&format!("{base} {}", sh_quote(ACCOUNTS_SQL))).await?;
    let characters = parse_characters(&rows)?;
    let accounts_total: i64 = records(&accounts)
        .next()
        .and_then(|r| r.first().map(|v| v.trim().to_string()))
        .context("no account count")?
        .parse()
        .context("account count is not a number")?;
    let mut store = store.lock().unwrap();
    store.replace_characters(&characters)?;
    store.set_meta("accounts_total", &accounts_total.to_string())?;
    store.set_meta("snapshot_ms", &now_ms.to_string())?;
    Ok(characters.len())
}

fn records(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.split(RECORD).filter(|r| !r.trim().is_empty()).map(|r| r.split(UNIT).collect())
}

pub fn parse_characters(text: &str) -> Result<Vec<Character>> {
    records(text)
        .map(|fields| {
            if fields.len() != 9 {
                bail!("character row has {} fields, expected 9", fields.len());
            }
            let number = |i: usize| -> Option<i64> { fields[i].trim().parse::<f64>().ok().map(|v| v as i64) };
            Ok(Character {
                account: fields[0].to_string(),
                name: fields[1].to_string(),
                deleted: fields[2].trim() == "1",
                level: number(3),
                profession: fields[4].to_string(),
                asc_class: fields[5].to_string(),
                online_secs: number(6),
                saved_at_ms: number(7),
                map: fields[8].to_string(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
