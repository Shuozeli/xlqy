//! What the admin tool ([`crate::admin`]) reads and writes in the save.
//!
//! Its log is in the save itself and not in a file of its own: a change of a
//! character and its log row are then one transaction, so a crash leaves
//! both or neither, and a save put back from a backup brings the log that
//! belongs to it. The tables are added when the tool is switched on, without
//! a new save version, so an older server still opens the save.

#![cfg_attr(not(unix), allow(dead_code))]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};

use super::local_sqlite::connect;
use crate::admin::places::{Kept, Part, Place};
use crate::storage_snapshot::Renamed;

const TABLES: &str = "CREATE TABLE IF NOT EXISTS admin_changes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at_ms INTEGER NOT NULL,
    operator TEXT NOT NULL,
    command TEXT NOT NULL,
    reason TEXT NOT NULL,
    item TEXT NOT NULL,
    backup TEXT NOT NULL,
    undoes INTEGER,
    finished_ms INTEGER
);
CREATE TABLE IF NOT EXISTS admin_change_characters (
    id INTEGER PRIMARY KEY,
    change_id INTEGER NOT NULL,
    account TEXT NOT NULL,
    character TEXT NOT NULL,
    online INTEGER NOT NULL,
    before_count INTEGER NOT NULL,
    after_count INTEGER NOT NULL,
    short_count INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS admin_change_characters_change
    ON admin_change_characters (change_id);
CREATE TABLE IF NOT EXISTS admin_change_parts (
    id INTEGER PRIMARY KEY,
    change_id INTEGER NOT NULL,
    account TEXT NOT NULL,
    character TEXT NOT NULL,
    place TEXT NOT NULL,
    slot INTEGER NOT NULL,
    quantity INTEGER NOT NULL,
    undone INTEGER NOT NULL DEFAULT 0,
    kept TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS admin_change_parts_change
    ON admin_change_parts (change_id);";

/// A change before its number is known.
#[derive(Debug, Clone)]
pub(crate) struct NewChange {
    pub operator: String,
    pub command: String,
    pub reason: String,
    pub item: String,
    /// The file name of the backup made before it.
    pub backup: String,
    /// The change this one takes back.
    pub undoes: Option<i64>,
}

#[derive(Debug, Clone)]
pub(crate) struct Change {
    pub id: i64,
    pub at_ms: i64,
    pub new: NewChange,
    /// `None`: the server stopped, or an error came, halfway.
    pub finished_ms: Option<i64>,
    pub characters: u64,
}

/// One character of a change.
#[derive(Debug, Clone)]
pub(crate) struct ChangedCharacter {
    pub name: String,
    pub online: bool,
    pub before: u64,
    pub after: u64,
    /// Units an undo did not find any more.
    pub short: u64,
}

/// What of a part has not been taken back yet.
#[derive(Debug, Clone)]
pub(crate) struct OpenPart {
    pub id: i64,
    pub account: String,
    pub character: String,
    pub left: u64,
    pub part: Part,
}

/// What a change did to one character: its log rows and, for a character who
/// is not in the world, its save.
#[derive(Debug, Clone)]
pub(crate) struct AdminSave {
    pub change_id: i64,
    pub account: String,
    pub character: String,
    pub before: u64,
    pub after: u64,
    pub short: u64,
    pub parts: Vec<Part>,
    /// Parts of an earlier change that this one takes back, and how much.
    pub undone: Vec<(i64, u64)>,
    /// `None`: the character is online, and the game saves it as always.
    pub offline: Option<OfflineSave>,
    /// Set when it is written: an offline save applies only to the very
    /// save it was made from.
    pub applied: Arc<AtomicBool>,
}

#[derive(Debug, Clone)]
pub(crate) struct OfflineSave {
    pub revision: i64,
    pub player_json: String,
    pub record_json: Option<String>,
    pub old_record_json: Option<String>,
    /// What the character owned before and after, for the item ledger.
    pub steps: Vec<xlqy3_shared::item_ledger::Step>,
}

fn stored_int(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn count(row: &Row<'_>, index: usize) -> rusqlite::Result<u64> {
    Ok(u64::try_from(row.get::<_, i64>(index)?).unwrap_or(0))
}

/// Add the tables of the log, when the server starts with the tool.
pub(crate) fn prepare(storage_url: &str) -> Result<()> {
    connect(storage_url)?
        .execute_batch(TABLES)
        .context("add the log of the admin tool to the save")
}

pub(crate) fn begin(storage_url: &str, at_ms: i64, new: &NewChange) -> Result<i64> {
    let connection = connect(storage_url)?;
    connection
        .execute(
            "INSERT INTO admin_changes (at_ms, operator, command, reason, item, backup, undoes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                at_ms,
                new.operator,
                new.command,
                new.reason,
                new.item,
                new.backup,
                new.undoes
            ],
        )
        .context("start the log of a change")?;
    Ok(connection.last_insert_rowid())
}

pub(crate) fn finish(storage_url: &str, id: i64, at_ms: i64) -> Result<()> {
    connect(storage_url)?.execute(
        "UPDATE admin_changes SET finished_ms = ?2 WHERE id = ?1",
        params![id, at_ms],
    )?;
    Ok(())
}

const CHANGE_COLUMNS: &str = "id, at_ms, operator, command, reason, item, backup, undoes,
    finished_ms, (SELECT COUNT(*) FROM admin_change_characters WHERE change_id = admin_changes.id)";

fn change_row(row: &Row<'_>) -> rusqlite::Result<Change> {
    Ok(Change {
        id: row.get(0)?,
        at_ms: row.get(1)?,
        new: NewChange {
            operator: row.get(2)?,
            command: row.get(3)?,
            reason: row.get(4)?,
            item: row.get(5)?,
            backup: row.get(6)?,
            undoes: row.get(7)?,
        },
        finished_ms: row.get(8)?,
        characters: count(row, 9)?,
    })
}

/// The latest changes, the newest first.
pub(crate) fn changes(storage_url: &str, limit: u32) -> Result<Vec<Change>> {
    let connection = connect(storage_url)?;
    let mut statement = connection.prepare(&format!(
        "SELECT {CHANGE_COLUMNS} FROM admin_changes ORDER BY id DESC LIMIT ?1"
    ))?;
    let rows = statement.query_map([limit], change_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn change(storage_url: &str, id: i64) -> Result<Option<Change>> {
    let sql = format!("SELECT {CHANGE_COLUMNS} FROM admin_changes WHERE id = ?1");
    Ok(connect(storage_url)?
        .query_row(&sql, [id], change_row)
        .optional()?)
}

pub(crate) fn changed_characters(storage_url: &str, id: i64) -> Result<Vec<ChangedCharacter>> {
    let connection = connect(storage_url)?;
    let mut statement = connection.prepare(
        "SELECT character, online, before_count, after_count, short_count
         FROM admin_change_characters WHERE change_id = ?1 ORDER BY id",
    )?;
    let rows = statement.query_map([id], |row| {
        Ok(ChangedCharacter {
            name: row.get(0)?,
            online: row.get(1)?,
            before: count(row, 2)?,
            after: count(row, 3)?,
            short: count(row, 4)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// What of the change `id` can still be taken back.
pub(crate) fn open_parts(storage_url: &str, id: i64) -> Result<Vec<OpenPart>> {
    let connection = connect(storage_url)?;
    let mut statement = connection.prepare(
        "SELECT id, account, character, quantity - undone, place, slot, quantity, kept
         FROM admin_change_parts WHERE change_id = ?1 AND undone < quantity ORDER BY id",
    )?;
    let rows = statement
        .query_map([id], |row| {
            let id = row.get(0)?;
            let account = row.get(1)?;
            let character = row.get(2)?;
            let left = count(row, 3)?;
            let place: String = row.get(4)?;
            let numbers = (count(row, 5)?, count(row, 6)?);
            let kept: String = row.get(7)?;
            Ok((id, account, character, left, place, numbers, kept))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter()
        .map(
            |(id, account, character, left, place, (slot, quantity), kept)| {
                let place = Place::from_key(&place).context("an unknown place in the log")?;
                let kept: Kept = serde_json::from_str(&kept).context("read a kept item")?;
                Ok(OpenPart {
                    id,
                    account,
                    character,
                    left,
                    part: Part {
                        place,
                        slot,
                        quantity,
                        kept,
                    },
                })
            },
        )
        .collect()
}

/// Write what a change did to one character. An offline save whose character
/// was saved, renamed or deleted since it was read is left out, with its log
/// rows; [`AdminSave::applied`] tells.
pub(super) fn write(tx: &Transaction<'_>, save: &AdminSave) -> Result<()> {
    if let Some(offline) = &save.offline {
        let changed = tx.execute(
            "UPDATE characters SET data = ?3, v3 = ?4, revision = revision + 1
             WHERE account = ?1 AND name = ?2 AND deleted = 0
               AND revision = ?5 AND v3 IS ?6",
            params![
                save.account,
                save.character,
                offline.player_json,
                offline.record_json,
                offline.revision,
                offline.old_record_json
            ],
        )?;
        if changed == 0 {
            return Ok(());
        }
    }
    tx.execute(
        "INSERT INTO admin_change_characters
             (change_id, account, character, online, before_count, after_count, short_count)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            save.change_id,
            save.account,
            save.character,
            save.offline.is_none(),
            stored_int(save.before),
            stored_int(save.after),
            stored_int(save.short)
        ],
    )?;
    for part in &save.parts {
        tx.execute(
            "INSERT INTO admin_change_parts
                 (change_id, account, character, place, slot, quantity, kept)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                save.change_id,
                save.account,
                save.character,
                part.place.key(),
                stored_int(part.slot),
                stored_int(part.quantity),
                serde_json::to_string(&part.kept).context("keep an item")?
            ],
        )?;
    }
    for (part, quantity) in &save.undone {
        tx.execute(
            "UPDATE admin_change_parts SET undone = MIN(quantity, undone + ?2) WHERE id = ?1",
            params![part, stored_int(*quantity)],
        )?;
    }
    save.applied.store(true, Ordering::Release);
    Ok(())
}

/// The log follows a renamed character, so its changes can still be undone.
pub(super) fn rename(tx: &Transaction<'_>, renamed: &Renamed) -> Result<()> {
    if !has_log(tx)? {
        return Ok(());
    }
    for table in ["admin_change_characters", "admin_change_parts"] {
        tx.execute(
            &format!("UPDATE {table} SET character = ?3 WHERE account = ?1 AND character = ?2"),
            params![renamed.account, renamed.old_name, renamed.new_name],
        )?;
    }
    Ok(())
}

fn has_log(connection: &Connection) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master
             WHERE type = 'table' AND name = 'admin_change_parts')",
        [],
        |row| row.get(0),
    )?)
}
