//! `feedback.sqlite3` beside the save: what players wrote. It is a file of
//! its own, so the save keeps its format and nobody has to open the save to
//! read a bug report. A worker writes it, never the game thread.

use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::{params, Connection};

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS feedback (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at_ms INTEGER NOT NULL,
    account TEXT NOT NULL,
    character TEXT NOT NULL,
    level INTEGER NOT NULL,
    map TEXT NOT NULL,
    x INTEGER NOT NULL,
    y INTEGER NOT NULL,
    text TEXT NOT NULL,
    details TEXT NOT NULL
);";

/// One feedback, with where the character stood.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Report {
    pub(crate) at_ms: u64,
    pub(crate) account: String,
    pub(crate) character: String,
    pub(crate) level: u8,
    pub(crate) map: String,
    pub(crate) x: u16,
    pub(crate) y: u16,
    pub(crate) text: String,
    pub(crate) details: String,
}

fn open(file: &Path) -> Result<Connection> {
    only_for_the_server(file)?;
    let connection = Connection::open(file).with_context(|| format!("open {}", file.display()))?;
    connection.busy_timeout(std::time::Duration::from_secs(1))?;
    connection.execute_batch(SCHEMA)?;
    Ok(connection)
}

/// Make the file, if it is not there, readable by nobody else.
#[cfg(unix)]
pub(crate) fn only_for_the_server(file: &Path) -> Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(file)
        .with_context(|| format!("make {}", file.display()))?;
    Ok(())
}

#[cfg(not(unix))]
pub(crate) fn only_for_the_server(_: &Path) -> Result<()> {
    Ok(())
}

/// Keep `report`; its number.
pub(super) fn add(file: &Path, report: &Report) -> Result<i64> {
    let connection = open(file)?;
    connection.execute(
        "INSERT INTO feedback (at_ms, account, character, level, map, x, y, text, details)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            i64::try_from(report.at_ms).unwrap_or(i64::MAX),
            report.account,
            report.character,
            report.level,
            report.map,
            report.x,
            report.y,
            report.text,
            report.details
        ],
    )?;
    Ok(connection.last_insert_rowid())
}

#[cfg(test)]
pub(super) fn all(file: &Path) -> Result<Vec<Report>> {
    let connection = open(file)?;
    let mut statement = connection.prepare(
        "SELECT at_ms, account, character, level, map, x, y, text, details FROM feedback ORDER BY id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(Report {
            at_ms: row.get::<_, i64>(0)?.unsigned_abs(),
            account: row.get(1)?,
            character: row.get(2)?,
            level: row.get(3)?,
            map: row.get(4)?,
            x: row.get(5)?,
            y: row.get(6)?,
            text: row.get(7)?,
            details: row.get(8)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
