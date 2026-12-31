//! Writing what the game saved: one batch, one transaction.

use anyhow::{anyhow, ensure, Context, Result};
use rusqlite::{params, Connection, Transaction, TransactionBehavior};

use super::super::{encode_guild_registry, encode_player};
use super::{
    connect, current_revision, next_revision, write_guild_registry, write_player,
    write_reward_ledger, SCHEMA,
};
use crate::storage_snapshot::{CharacterRows, Renamed, SnapshotBatch};
use crate::v3_store::V3PlayerRecord;

/// A batch as it goes into storage, made before its transaction starts so
/// that other writers wait only for the writing itself.
struct Encoded<'a> {
    /// Each character with its save and its 3.0 record.
    characters: Vec<(&'a CharacterRows, String, Option<String>)>,
    /// Records of characters who left, by account and name.
    records: Vec<(&'a (String, String), String)>,
    /// The guilds, with their revision.
    guilds: Option<(i64, String)>,
}

fn encode_record(record: &V3PlayerRecord, name: &str) -> Result<String> {
    crate::v3_store::encode(record)
        .map_err(|error| anyhow!(error))
        .with_context(|| format!("encode the 3.0 record of '{name}'"))
}

impl<'a> Encoded<'a> {
    fn new(batch: &'a SnapshotBatch) -> Result<Self> {
        let characters = batch.characters.values().map(|rows| {
            let name = &rows.player.name;
            let json = encode_player(&rows.player).with_context(|| format!("encode '{name}'"))?;
            let record = rows.v3_record.as_ref();
            let record = record
                .map(|record| encode_record(record, name))
                .transpose()?;
            Ok((rows, json, record))
        });
        let records = batch.v3.records.iter();
        let records = records.map(|(key, record)| Ok((key, encode_record(record, &key.1)?)));
        let guilds = batch.guild_registry.as_ref().map(|(revision, registry)| {
            let json = encode_guild_registry(registry).context("encode the guilds")?;
            anyhow::Ok(((*revision).max(0), json))
        });
        Ok(Self {
            characters: characters.collect::<Result<_>>()?,
            records: records.collect::<Result<_>>()?,
            guilds: guilds.transpose()?,
        })
    }
}

/// Write `batch` whole or not at all. The error names the character and the
/// step, to find the bug; nobody is left out because of it.
pub(in crate::db) fn write_batch(
    connection: &mut Connection,
    batch: &SnapshotBatch,
) -> Result<()> {
    let encoded = Encoded::new(batch)?;
    // Dropping the transaction on the way out undoes it.
    let tx = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .context("start a transaction")?;
    let version: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    ensure!(
        version == SCHEMA.latest_version(),
        "another program changed the storage schema to version {version}"
    );
    write_all(&tx, batch, &encoded)?;
    tx.commit().context("commit")
}

/// Drop the rows of given-up names, save the characters, guilds and ledger
/// rows and queue the restorations. A row storage already holds a newer
/// revision of is left alone.
fn write_all(tx: &Transaction<'_>, batch: &SnapshotBatch, encoded: &Encoded<'_>) -> Result<()> {
    for renamed in &batch.renamed {
        rename(tx, renamed)
            .with_context(|| format!("rename '{}' to '{}'", renamed.old_name, renamed.new_name))?;
    }
    for (rows, json, record) in &encoded.characters {
        write_character(tx, rows, json, record.as_deref())
            .with_context(|| format!("write '{}'", rows.player.name))?;
    }
    // After the characters: an offline one may just have been saved.
    for save in &batch.admin {
        super::super::admin_log::write(tx, save)
            .with_context(|| format!("log an admin change of '{}'", save.character))?;
    }
    for ((account, name), record) in &encoded.records {
        crate::v3_store::write_record(tx, account, name, record)
            .with_context(|| format!("write the 3.0 record of '{name}'"))?;
    }
    for (week_key, entry) in &batch.v3.tower {
        crate::v3_store::write_tower_row(tx, week_key, entry)
            .with_context(|| format!("write the tower result of '{}'", entry.player_name))?;
    }
    if let Some((revision_hint, json)) = &encoded.guilds {
        write_guild_registry(tx, *revision_hint, json).context("write the guilds")?;
    }
    for redeemed in &batch.gift_codes {
        super::super::gift_codes::redeem(tx, redeemed)
            .with_context(|| format!("use up the gift code of '{}'", redeemed.character))?;
    }
    for given in &batch.given {
        super::super::gift_codes::give(tx, given)
            .with_context(|| format!("note the gift of '{}'", given.by.character))?;
    }
    if let Some(bosses) = &batch.v3.bosses {
        super::super::kept_bosses::write(tx, bosses).context("write the world bosses")?;
    }
    if let Some(teams) = &batch.teams {
        super::super::kept_teams::write(tx, teams).context("write the teams")?;
    }
    if let Some(seats) = &batch.run_seats {
        super::super::run_seats::write(tx, seats).context("write the places in runs")?;
    }
    write_reward_ledger(tx, &batch.reward_ledger).context("write the reward ledger")?;
    for name in &batch.restores {
        tx.execute("INSERT INTO restore_commands (name) VALUES (?1)", [name])
            .with_context(|| format!("bring back '{name}'"))?;
    }
    Ok(())
}

/// The row moves, with everything in it.
fn rename(tx: &Transaction<'_>, renamed: &Renamed) -> Result<()> {
    tx.execute(
        "UPDATE OR REPLACE characters SET name = ?3 WHERE account = ?1 AND name = ?2",
        params![renamed.account, renamed.old_name, renamed.new_name],
    )?;
    crate::v3_store::rename_tower_rows(tx, &renamed.old_name, &renamed.new_name)?;
    super::super::admin_log::rename(tx, renamed)?;
    tx.execute(
        "DELETE FROM active_names WHERE folded_name = ?1",
        [renamed.old_name.to_ascii_lowercase()],
    )?;
    Ok(())
}

fn write_character(
    tx: &Transaction<'_>,
    rows: &CharacterRows,
    json: &str,
    record: Option<&str>,
) -> Result<()> {
    let (account, name) = (&rows.account, &rows.player.name);
    let revision_hint = rows.revision_hint.max(0);
    let current = current_revision(tx, account, name)?;
    if current > revision_hint {
        return Ok(());
    }
    let revision = next_revision(current, revision_hint)?;
    write_player(tx, account, &rows.player, json, revision)?;
    if let Some(record) = record {
        crate::v3_store::write_record(tx, account, name, record)?;
    }
    Ok(())
}

/// Write to the database without changing anything: a server that cannot
/// save does not start.
pub(in crate::db) fn check_writable(storage_url: &str) -> Result<()> {
    let mut connection = connect(storage_url).context("open the database")?;
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.pragma_update(None, "user_version", version)?;
    tx.commit()?;
    Ok(())
}
