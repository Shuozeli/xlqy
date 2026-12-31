//! The 礼包码 in the save ([`crate::gift_codes`]): their hashes, never the
//! codes, and never the 2.0 account one was made for.

use std::path::Path;

use anyhow::{ensure, Context, Result};
use rusqlite::{params, Connection, OpenFlags, Transaction, TransactionBehavior};
use xlqy3_shared::models::PlayerState;

use super::{decode_player, local_sqlite};
use crate::gift_codes::{CodeHash, Given, Past, Redeemed, StoredCode};

/// Version 6 of the save.
pub(super) const SCHEMA: &str = "CREATE TABLE gift_codes (
    code_hash TEXT PRIMARY KEY NOT NULL,
    batch TEXT NOT NULL,
    online_hours INTEGER NOT NULL,
    tower_floor INTEGER NOT NULL,
    enhance_stars INTEGER NOT NULL,
    pet_aptitude INTEGER NOT NULL,
    saved_wan INTEGER NOT NULL,
    redeemed_by TEXT,
    redeemed_character TEXT,
    redeemed_at_ms INTEGER
) WITHOUT ROWID;
PRAGMA user_version = 6;";

/// Every code, for the start of the server.
pub(crate) fn load(storage_url: &str) -> Result<Vec<StoredCode>> {
    let connection = local_sqlite::connect(storage_url)?;
    let mut statement = connection.prepare(
        "SELECT code_hash, batch, online_hours, tower_floor, enhance_stars, pet_aptitude,
                saved_wan, redeemed_by FROM gift_codes",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(StoredCode {
            hash: CodeHash(row.get(0)?),
            batch: row.get(1)?,
            past: Past {
                online_hours: row.get(2)?,
                tower_floor: row.get(3)?,
                enhance_stars: row.get(4)?,
                pet_aptitude: row.get(5)?,
                saved_wan: row.get(6)?,
            },
            redeemed_by: row.get(7)?,
        })
    })?;
    rows.collect::<rusqlite::Result<_>>()
        .context("read the gift codes")
}

/// Whether the codes of `batch` have been made.
pub(crate) fn has_batch(storage_url: &str, batch: &str) -> Result<bool> {
    let connection = local_sqlite::connect(storage_url)?;
    batch_exists(&connection, batch)
}

fn batch_exists(connection: &Connection, batch: &str) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM gift_codes WHERE batch = ?1)",
        [batch],
        |row| row.get(0),
    )?)
}

/// Add a batch of new codes, each with the past of its owner. `before_commit` runs when
/// they are written but not yet kept; when it fails, none of them are.
pub(crate) fn add_batch(
    storage_url: &str,
    batch: &str,
    codes: &[(CodeHash, Past)],
    before_commit: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let mut connection = local_sqlite::connect(storage_url)?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    ensure!(
        !batch_exists(&tx, batch)?,
        "the codes of batch '{batch}' have been made already"
    );
    for (hash, past) in codes {
        tx.execute(
            "INSERT INTO gift_codes (code_hash, batch, online_hours, tower_floor, enhance_stars,
                 pet_aptitude, saved_wan) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                hash.0,
                batch,
                past.online_hours,
                past.tower_floor,
                past.enhance_stars,
                past.pet_aptitude,
                past.saved_wan
            ],
        )?;
    }
    before_commit()?;
    tx.commit()?;
    Ok(())
}

/// The game found the code unused, so its row is, too.
pub(super) fn redeem(tx: &Transaction<'_>, redeemed: &Redeemed) -> Result<()> {
    let changed = tx.execute(
        "UPDATE gift_codes SET redeemed_by = ?2, redeemed_character = ?3, redeemed_at_ms = ?4
         WHERE code_hash = ?1 AND redeemed_by IS NULL",
        params![
            redeemed.hash.0,
            redeemed.account,
            redeemed.character,
            i64::try_from(redeemed.at_ms).unwrap_or(i64::MAX)
        ],
    )?;
    ensure!(changed == 1, "it is not there, or was used before");
    Ok(())
}

/// The game found that the account does not have the gift yet, so there is no
/// row for the two.
pub(super) fn give(tx: &Transaction<'_>, given: &Given) -> Result<()> {
    let Given { gift, by } = given;
    tx.execute(
        "INSERT INTO gift_codes (code_hash, batch, online_hours, tower_floor, enhance_stars,
             pet_aptitude, saved_wan, redeemed_by, redeemed_character, redeemed_at_ms)
         VALUES (?1, ?2, 0, 0, 0, 0, 0, ?3, ?4, ?5)",
        params![
            by.hash.0,
            gift,
            by.account,
            by.character,
            i64::try_from(by.at_ms).unwrap_or(i64::MAX)
        ],
    )?;
    Ok(())
}

/// The accounts of another save and their stored passwords, as they are there.
/// The file is opened for reading only.
pub(crate) fn passwords_of(path: &Path) -> Result<Vec<(String, String)>> {
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .with_context(|| format!("open {}", path.display()))?;
    let mut statement = connection.prepare("SELECT account, password FROM accounts ORDER BY account")?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    rows.collect::<rusqlite::Result<_>>().context("read the old accounts")
}

/// The characters of another save, by account. The file is opened for reading
/// only: neither it nor its version changes. Deleted characters do not count.
pub(crate) fn characters_of(path: &Path) -> Result<Vec<(String, PlayerState)>> {
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .with_context(|| format!("open {}", path.display()))?;
    let mut statement = connection
        .prepare("SELECT account, name, data FROM characters WHERE deleted = 0 ORDER BY account")?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter()
        .map(|(account, name, json)| {
            let (player, _) =
                decode_player(&json).with_context(|| format!("the character '{name}'"))?;
            Ok((account, player))
        })
        .collect()
}
