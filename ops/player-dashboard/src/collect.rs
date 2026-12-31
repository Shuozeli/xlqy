//! Read-only collection from the game host over SSH.
//!
//! Three remote commands, all read-only:
//!
//! * **follow:** `journalctl -f` of the server's journal in export format,
//!   filtered on the host to the lines `activity::parse_line` knows and
//!   resumed from the last journald cursor. It runs for as long as the
//!   connection lasts, so logins and logouts arrive within a second.
//! * **ingest:** the same lines fetched once (the first run, or a backfill of
//!   a previous host with `--since`/`--until`).
//! * **poll:** `sqlite3 -readonly -ascii` over the save. It sends the save
//!   revision the dashboard already holds of every character, so the host
//!   parses only the characters whose save changed. It never selects password
//!   columns.
//!
//! The characters' 日志 and the players' feedback are read the same way, in
//! `event_log.rs` and `feedback.rs`.
//!
//! `Remote` is a trait so tests never open a connection.

use std::future::Future;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{bail, ensure, Context, Result};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt};
use tokio::process::{Child, Command};

use crate::act::parse_presence;
use crate::activity::{parse_line, Event, REMOTE_GREP};
use crate::store::{Applied, Character, Known, Poll, Store};

const CURSOR_PREFIX: &str = "-- cursor: ";
/// `sqlite3 -ascii` separators: unit (field) and record.
const UNIT: char = '\u{1f}';
const RECORD: char = '\u{1e}';
/// Longest journal field accepted from the export stream.
const MAX_FIELD: usize = 1 << 20;

pub trait Remote: Sync {
    /// Runs one shell command line on the game host; returns its stdout.
    fn run(&self, command: &str) -> impl Future<Output = Result<String>> + Send;
}

/// `ssh <prefix...> '<command>'`; one-off commands are killed after `timeout`.
pub struct Ssh {
    pub prefix: Vec<String>,
    pub timeout: Duration,
}

impl Ssh {
    fn command(&self, command: &str) -> Result<Command> {
        let (program, args) = self.prefix.split_first().context("empty --ssh command")?;
        let mut cmd = Command::new(program);
        cmd.args(args)
            .arg(command)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        Ok(cmd)
    }

    /// Starts a long-running remote command; its stdout is piped.
    pub fn spawn(&self, command: &str) -> Result<Child> {
        let program = self.prefix.first().cloned().unwrap_or_default();
        self.command(command)?.spawn().with_context(|| format!("start {program}"))
    }
}

impl Remote for Ssh {
    async fn run(&self, command: &str) -> Result<String> {
        let child = self.spawn(command)?;
        let output = tokio::time::timeout(self.timeout, child.wait_with_output())
            .await
            .with_context(|| format!("remote command took longer than {:?}", self.timeout))??;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            bail!("remote command failed ({}): {}", output.status, short(&stderr));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

fn short(text: &str) -> String {
    text.trim().chars().take(300).collect()
}

/// Quotes one word for a POSIX shell.
pub fn sh_quote(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// Quotes one SQL string literal.
pub fn sql_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

// ---- journal: one-off ingest ------------------------------------------------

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

// ---- journal: live follow ---------------------------------------------------

/// `journalctl -f` in export format from just after `cursor`, filtered on the
/// host by journald's own `--grep`.
pub fn follow_command(unit: &str, cursor: &str) -> String {
    let args = [
        "journalctl".to_string(),
        "-u".into(),
        unit.into(),
        "-f".into(),
        "-o".into(),
        "export".into(),
        "--output-fields=MESSAGE".into(),
        format!("--after-cursor={cursor}"),
        format!("--grep={REMOTE_GREP}"),
    ];
    let quoted: Vec<String> = args.iter().map(|a| sh_quote(a)).collect();
    format!("exec {}", quoted.join(" "))
}

/// One entry of the journal export format.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportRecord {
    pub cursor: Option<String>,
    pub message: Option<String>,
}

impl ExportRecord {
    fn set(&mut self, key: &[u8], value: &[u8]) {
        let value = String::from_utf8_lossy(value).into_owned();
        match key {
            b"__CURSOR" => self.cursor = Some(value),
            b"MESSAGE" => self.message = Some(value),
            _ => {}
        }
    }
}

/// Reads the next export entry: `KEY=value` lines, or a binary field (its
/// name line, a little-endian u64 length, the bytes, a newline), ended by an
/// empty line. `None` at the end of the stream.
pub async fn next_record<R: AsyncBufRead + Unpin>(reader: &mut R) -> Result<Option<ExportRecord>> {
    let mut record = ExportRecord::default();
    let mut fields = 0;
    loop {
        let mut line = Vec::new();
        if reader.read_until(b'\n', &mut line).await? == 0 {
            return Ok((fields > 0).then_some(record));
        }
        if line.last() == Some(&b'\n') {
            line.pop();
        }
        if line.is_empty() {
            if fields > 0 {
                return Ok(Some(record));
            }
            continue;
        }
        fields += 1;
        match line.iter().position(|&b| b == b'=') {
            Some(eq) => record.set(&line[..eq], &line[eq + 1..]),
            None => {
                let mut size = [0u8; 8];
                reader.read_exact(&mut size).await.context("journal export: truncated binary field")?;
                let size = u64::from_le_bytes(size) as usize;
                ensure!(size <= MAX_FIELD, "journal export: field of {size} bytes");
                let mut value = vec![0u8; size + 1];
                reader.read_exact(&mut value).await.context("journal export: truncated binary field")?;
                ensure!(value.pop() == Some(b'\n'), "journal export: binary field without its newline");
                record.set(&line, &value);
            }
        }
    }
}

/// Stores one followed entry: its session event or presence line (if it is a
/// line the dashboard knows) and its cursor. Returns whether it was new.
pub fn apply_record(store: &Mutex<Store>, source: &str, record: &ExportRecord, now_ms: i64) -> Result<bool> {
    let message = record.message.as_deref().unwrap_or_default();
    let store = &mut store.lock().unwrap();
    let added = if let Some(event) = parse_line(message) {
        store.add_events(source, std::slice::from_ref(&event))? > 0
    } else if let Some(presence) = parse_presence(message) {
        store.add_presence(&presence)?
    } else {
        false
    };
    if let Some(cursor) = &record.cursor {
        store.set_cursor(source, cursor, now_ms)?;
    }
    Ok(added)
}

/// Follows the journal until the stream ends; `on_entry(added)` runs after
/// every entry. Always returns an error: the stream is not meant to end.
pub async fn follow(
    store: &Mutex<Store>,
    remote: &Ssh,
    source: &str,
    unit: &str,
    mut on_entry: impl FnMut(bool),
) -> Result<()> {
    let cursor = store
        .lock()
        .unwrap()
        .cursor(source)?
        .with_context(|| format!("source {source:?} has no cursor yet"))?;
    let mut child = remote.spawn(&follow_command(unit, &cursor))?;
    let stdout = child.stdout.take().context("no stdout")?;
    let mut stderr = child.stderr.take().context("no stderr")?;
    let errors = tokio::spawn(async move {
        let mut text = Vec::new();
        let _ = (&mut stderr).take(4096).read_to_end(&mut text).await;
        String::from_utf8_lossy(&text).into_owned()
    });
    let mut reader = tokio::io::BufReader::new(stdout);
    while let Some(record) = next_record(&mut reader).await? {
        let added = apply_record(store, source, &record, crate::web::now_ms())?;
        on_entry(added);
    }
    let status = child.wait().await?;
    let errors = errors.await.unwrap_or_default();
    bail!("journal follow ended ({status}): {}", short(&errors))
}

// ---- save poll --------------------------------------------------------------

/// The SQL of one poll: `C` rows (all characters when `full`, else those whose
/// save revision differs from `known`) and one `A` row (the account count).
pub fn poll_sql(known: &[Known], full: bool) -> String {
    let known_rows = if known.is_empty() {
        "SELECT NULL, NULL, NULL WHERE 0".to_string()
    } else {
        let rows: Vec<String> =
            known.iter().map(|k| format!("({}, {}, {})", sql_quote(&k.account), sql_quote(&k.name), k.revision)).collect();
        format!("VALUES {}", rows.join(", "))
    };
    let p = |path: &str| format!("json_extract(c.data, '$.player.{path}')");
    format!(
        "WITH known(account, name, revision) AS ({known_rows}) \
         SELECT 'C', c.account, c.name, c.deleted, c.revision, {}, {}, {}, {}, \
         json_extract(c.data, '$.saved_at_unix_ms'), {}, {}, {}, {}, {}, {}, {} \
         FROM characters c LEFT JOIN known k ON k.account = c.account AND k.name = c.name \
         WHERE {} OR k.revision IS NULL OR k.revision <> c.revision; \
         SELECT 'A', count(*) FROM accounts;",
        p("level"),
        p("profession"),
        p("asc_class"),
        p("online_time_secs"),
        p("map"),
        p("x"),
        p("y"),
        p("gold"),
        p("exp"),
        p("on_sale"),
        p("guild_name"),
        if full { 1 } else { 0 }
    )
}

/// The game's SQLite save on the host, and the account the game server runs
/// as (`owner`).
///
/// The server closes the save when nothing was written for a while, so its
/// `-wal` and `-shm` files come and go. A reader running as root that opens the save
/// while they are gone creates them as root and only then hands them to the
/// owner; a server write in that gap fails with "unable to open database
/// file", and that save is lost. So the read runs as `owner` (`setpriv`,
/// the SSH login being root; unlike `runuser` it opens no PAM session, so it
/// writes nothing to the host's journal); `None` when the login already is
/// the owner.
#[derive(Debug, Clone)]
pub struct Save {
    pub path: String,
    pub owner: Option<String>,
}

/// How long the reader waits for a lock the server holds before giving up.
const READ_BUSY_TIMEOUT_MS: u32 = 5_000;

/// What to put before a command so that it runs as `owner`.
pub(crate) fn as_owner(owner: Option<&str>) -> String {
    owner.map_or(String::new(), |owner| {
        let owner = sh_quote(owner);
        format!("setpriv --reuid {owner} --regid {owner} --init-groups -- ")
    })
}

/// Reads an SQLite file of the game on the host, as `owner`.
pub(crate) fn sqlite_command(owner: Option<&str>, path: &str, sql: &str) -> String {
    sqlite_on(owner, &sh_quote(path), sql)
}

/// The same with the file as a word of the shell.
pub(crate) fn sqlite_on(owner: Option<&str>, file: &str, sql: &str) -> String {
    format!(
        "{}sqlite3 -readonly -ascii -noheader -cmd {} {} {}",
        as_owner(owner),
        sh_quote(&format!(".timeout {READ_BUSY_TIMEOUT_MS}")),
        file,
        sh_quote(sql)
    )
}

pub fn poll_command(save: &Save, known: &[Known], full: bool) -> String {
    sqlite_command(save.owner.as_deref(), &save.path, &poll_sql(known, full))
}

pub(crate) fn records(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.split(RECORD).filter(|r| !r.trim().is_empty()).map(|r| r.split(UNIT).collect())
}

/// Reads a text column selected with `hex()`.
pub(crate) fn unhex(field: &str) -> Result<String> {
    let bytes = field
        .as_bytes()
        .chunks(2)
        .map(|pair| std::str::from_utf8(pair).ok().filter(|p| p.len() == 2).and_then(|p| u8::from_str_radix(p, 16).ok()))
        .collect::<Option<Vec<u8>>>()
        .context("text is not hex")?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn number(field: &str) -> Option<i64> {
    let field = field.trim();
    field.parse::<i64>().ok().or_else(|| field.parse::<f64>().ok().map(|v| v as i64))
}

/// Parses a poll's output. Fails on a row of the wrong shape.
pub fn parse_poll(text: &str, full: bool) -> Result<Poll> {
    let mut poll = Poll { full, ..Poll::default() };
    for fields in records(text) {
        let n = |i: usize| number(fields[i]);
        let s = |i: usize| fields[i].to_string();
        match fields[0].trim() {
            "C" => {
                ensure!(fields.len() == 17, "character row has {} fields, expected 17", fields.len());
                poll.characters.push(Character {
                    account: s(1),
                    name: s(2),
                    deleted: n(3) == Some(1),
                    revision: n(4).context("character row without a revision")?,
                    level: n(5),
                    profession: s(6),
                    asc_class: s(7),
                    online_secs: n(8),
                    saved_at_ms: n(9),
                    map: s(10),
                    x: n(11),
                    y: n(12),
                    gold: n(13),
                    exp: n(14),
                    vending: n(15) == Some(1),
                    guild: s(16),
                });
            }
            "A" => {
                ensure!(fields.len() == 2, "account row has {} fields, expected 2", fields.len());
                poll.accounts_total = Some(n(1).context("account count is not a number")?);
            }
            other => bail!("unknown poll row {other:?}"),
        }
    }
    ensure!(poll.accounts_total.is_some(), "the poll returned no account count");
    Ok(poll)
}

/// Reads what changed in the save since the last poll and stores it.
pub async fn poll(store: &Mutex<Store>, remote: &impl Remote, save: &Save, full: bool) -> Result<Applied> {
    let known = store.lock().unwrap().known()?;
    let poll = parse_poll(&remote.run(&poll_command(save, &known, full)).await?, full)?;
    let applied = store.lock().unwrap().apply_poll(&poll)?;
    Ok(applied)
}

#[cfg(test)]
pub(crate) mod tests;
