//! Durable, process-local storage: the server's only storage backend.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use xlqy3_shared::models::{CharBrief, PlayerState};

use super::{
    decode_guild_registry, decode_player, encode_guild_registry, encode_player, AccountRuntime,
    CharacterCommandDrain, LoadedGuildRegistry, LoadedPlayer, SourceCharacterCreationOutcome,
};

/// 1: accounts, characters, names, restore queue, guild registry.
/// 2 (2026-11-19): `reward_ledger`, the durable record of every grant of the
/// rewards core (活跃度 chests, 签到, 满级经验转元神).
const SCHEMA_VERSION: i64 = 2;

pub(super) const SCHEMA_V1: &str = "CREATE TABLE IF NOT EXISTS accounts (
    account TEXT PRIMARY KEY NOT NULL,
    password TEXT NOT NULL,
    account_kind INTEGER NOT NULL DEFAULT 0,
    member_remaining_seconds INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS characters (
    account TEXT NOT NULL,
    name TEXT NOT NULL,
    data TEXT NOT NULL,
    revision INTEGER NOT NULL,
    deleted INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account, name)
);
CREATE TABLE IF NOT EXISTS active_names (
    folded_name TEXT PRIMARY KEY NOT NULL,
    account TEXT NOT NULL,
    name TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS restore_commands (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS guild_registry (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    data TEXT NOT NULL,
    revision INTEGER NOT NULL
);
PRAGMA user_version = 1;";

/// `items` is `name*quantity` joined by `|` (validated names never contain
/// either separator); there is no JSON in the ledger.
const SCHEMA_V2: &str = "CREATE TABLE IF NOT EXISTS reward_ledger (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at_unix_ms INTEGER NOT NULL,
    account TEXT NOT NULL,
    character TEXT NOT NULL,
    source TEXT NOT NULL,
    day INTEGER NOT NULL,
    gold INTEGER NOT NULL DEFAULT 0,
    numen INTEGER NOT NULL DEFAULT 0,
    item_gold INTEGER NOT NULL DEFAULT 0,
    items TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS reward_ledger_character_day
    ON reward_ledger (character, day);
CREATE INDEX IF NOT EXISTS reward_ledger_day_source
    ON reward_ledger (day, source);
PRAGMA user_version = 2;";

pub(super) fn handles(storage_url: &str) -> bool {
    storage_url.starts_with("sqlite:")
}

fn file_path(storage_url: &str) -> Result<PathBuf> {
    // Never echo the URL: a leftover Redis URL may carry a password.
    if storage_url.starts_with("redis://") || storage_url.starts_with("rediss://") {
        bail!("Redis storage was removed; use a local SQLite storage URL (sqlite:/absolute/path/save.sqlite3)");
    }
    let raw = storage_url
        .strip_prefix("sqlite://")
        .or_else(|| storage_url.strip_prefix("sqlite:"))
        .context("unsupported storage URL; expected sqlite:/absolute/path/save.sqlite3")?;
    if raw.is_empty()
        || raw.starts_with("//")
        || raw.chars().any(|ch| matches!(ch, '?' | '#' | '%' | '\0'))
        || !Path::new(raw).is_absolute()
        || Path::new(raw).file_name().is_none()
        || Path::new(raw)
            .components()
            .any(|component| component == Component::ParentDir)
    {
        bail!("SQLite storage URL must name an absolute local file without authority, query, fragment, escaping, or parent traversal");
    }
    Ok(PathBuf::from(raw))
}

pub(super) fn connect(storage_url: &str) -> Result<Connection> {
    let path = file_path(storage_url)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("create SQLite storage directory '{}'", parent.display()))?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
        {
            Ok(file) => drop(file),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("create SQLite storage '{}'", path.display()));
            }
        }
    }
    let mut connection = Connection::open(&path)
        .with_context(|| format!("open SQLite storage '{}'", path.display()))?;
    connection.busy_timeout(Duration::from_secs(10))?;
    // Write-ahead logging: the background snapshot mirror and a session's
    // save no longer block each other's readers, so a session waiting on
    // storage (sometimes under the world lock) is not stalled behind it.
    let _: String =
        connection.pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0))?;
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    match version {
        0 | 1 => {
            let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            // Another opener may have initialized or migrated the file while
            // we waited for the write lock. Recheck under that lock.
            let mut locked_version: i64 =
                tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
            if locked_version == 0 {
                let existing_objects: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM sqlite_master
                     WHERE type IN ('table', 'view', 'trigger') AND name NOT LIKE 'sqlite_%'",
                    [],
                    |row| row.get(0),
                )?;
                if existing_objects != 0 {
                    bail!("refusing unversioned nonempty SQLite storage");
                }
                tx.execute_batch(SCHEMA_V1)?;
                locked_version = 1;
            }
            if locked_version == 1 {
                tx.execute_batch(SCHEMA_V2)?;
                locked_version = 2;
            }
            if locked_version != SCHEMA_VERSION {
                bail!("unsupported SQLite storage schema version {locked_version}");
            }
            tx.commit()?;
        }
        SCHEMA_VERSION => {}
        other => bail!("unsupported SQLite storage schema version {other}"),
    }
    Ok(connection)
}

#[cfg(any(test, feature = "test-world-harness"))]
pub(super) fn stored_row_count(storage_url: &str) -> Result<i64> {
    let connection = connect(storage_url)?;
    let mut total = 0;
    for table in [
        "accounts",
        "characters",
        "active_names",
        "restore_commands",
        "guild_registry",
        "reward_ledger",
    ] {
        total += connection.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
            row.get::<_, i64>(0)
        })?;
    }
    Ok(total)
}

pub(super) fn init_schema(storage_url: &str) -> Result<()> {
    let _ = connect(storage_url)?;
    Ok(())
}

pub(super) fn verify_account(storage_url: &str, account: &str, password: &str) -> Result<bool> {
    // One rule for every mode (source LoginMain): the password is always
    // checked; a new account name is created on first login.
    verify_account_strict(storage_url, account, password)
}

/// Standalone-install policy: logging in with an account name that does not
/// exist yet creates it (same name/password rules as registration, password
/// hashed); an existing account needs its password. A legacy plaintext row is
/// accepted once and upgraded to a hash.
pub(super) fn verify_account_strict(
    storage_url: &str,
    account: &str,
    password: &str,
) -> Result<bool> {
    let connection = connect(storage_url)?;
    let stored: Option<String> = connection
        .query_row(
            "SELECT password FROM accounts WHERE account = ?1",
            [account],
            |row| row.get(0),
        )
        .optional()?;
    let Some(stored) = stored else {
        if super::validate_credentials(account, password).is_err() {
            return Ok(false);
        }
        // A concurrent first login for the same name may win the insert;
        // then this login must still match the password it stored.
        if register_account(storage_url, account, password)? {
            return Ok(true);
        }
        return verify_account_strict(storage_url, account, password);
    };
    match super::password::check(&stored, password) {
        super::password::Check::Match => Ok(true),
        super::password::Check::LegacyMatch => {
            connection.execute(
                "UPDATE accounts SET password = ?2 WHERE account = ?1",
                params![account, super::password::hash(password)?],
            )?;
            Ok(true)
        }
        super::password::Check::Mismatch => Ok(false),
    }
}

/// Create an account. Returns `false` when the account already exists.
pub(super) fn register_account(storage_url: &str, account: &str, password: &str) -> Result<bool> {
    let connection = connect(storage_url)?;
    let inserted = connection.execute(
        "INSERT OR IGNORE INTO accounts (account, password) VALUES (?1, ?2)",
        params![account, super::password::hash(password)?],
    )?;
    Ok(inserted == 1)
}

pub(super) fn account_exists(storage_url: &str, account: &str) -> Result<bool> {
    let connection = connect(storage_url)?;
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM accounts WHERE account = ?1)",
        [account],
        |row| row.get::<_, bool>(0),
    )?)
}

pub(super) fn load_account_runtime(storage_url: &str, account: &str) -> Result<AccountRuntime> {
    let connection = connect(storage_url)?;
    Ok(connection
        .query_row(
            "SELECT account_kind, member_remaining_seconds FROM accounts WHERE account = ?1",
            [account],
            |row| {
                Ok(AccountRuntime {
                    kind: row.get(0)?,
                    member_remaining_seconds: row.get(1)?,
                })
            },
        )
        .optional()?
        .unwrap_or_default())
}

pub(super) fn list_chars(storage_url: &str, account: &str) -> Result<Vec<CharBrief>> {
    let connection = connect(storage_url)?;
    let mut statement = connection
        .prepare("SELECT name FROM characters WHERE account = ?1 AND deleted = 0 ORDER BY name")?;
    let names = statement
        .query_map([account], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(statement);
    drop(connection);
    names
        .into_iter()
        .filter_map(|name| {
            // Same semantics as load_player_record: migrated envelopes are
            // rewritten before a character is shown.
            match super::load_player_record(storage_url, account, &name) {
                Ok(Some(record)) => Some(Ok(record.player)),
                Ok(None) => None,
                Err(error) => Some(Err(error)),
            }
        })
        .map(|player| {
            let player = player?;
            Ok(CharBrief {
                name: player.name,
                level: player.level,
                profession: player.profession,
                gender: player.gender,
                map: player.map,
                portrait: player.portrait,
            })
        })
        .collect()
}

pub(super) fn active_players(storage_url: &str) -> Result<Vec<PlayerState>> {
    let connection = connect(storage_url)?;
    let mut statement = connection.prepare("SELECT data FROM characters WHERE deleted = 0")?;
    let saves = statement
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut players = saves
        .iter()
        .map(|json| decode_player(json).map(|(player, _)| player))
        .collect::<Result<Vec<_>>>()?;
    players.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(players)
}

/// Every active character with its account and revision, in account/name
/// order. Saves are decoded (and migrated in memory) like a login.
pub(super) fn active_player_records(storage_url: &str) -> Result<Vec<(String, LoadedPlayer)>> {
    let connection = connect(storage_url)?;
    let mut statement = connection.prepare(
        "SELECT account, data, revision FROM characters WHERE deleted = 0 ORDER BY account, name",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter()
        .map(|(account, json, revision)| {
            let (player, _) = decode_player(&json)
                .with_context(|| format!("decode a character of account '{account}'"))?;
            Ok((account, LoadedPlayer { player, revision }))
        })
        .collect()
}

pub(super) fn deleted_character_counts(storage_url: &str) -> Result<HashMap<String, u32>> {
    let connection = connect(storage_url)?;
    let mut statement = connection.prepare("SELECT data FROM characters WHERE deleted <> 0")?;
    let saves = statement
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut counts = HashMap::new();
    for json in saves {
        let player = decode_player(&json)?.0;
        *counts.entry(player.name).or_insert(0) += 1;
    }
    Ok(counts)
}

pub(super) fn load_player_record(
    storage_url: &str,
    account: &str,
    name: &str,
) -> Result<Option<LoadedPlayer>> {
    let connection = connect(storage_url)?;
    let row = connection
        .query_row(
            "SELECT data, revision FROM characters
             WHERE account = ?1 AND name = ?2 AND deleted = 0",
            params![account, name],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
        )
        .optional()?;
    let Some((json, revision)) = row else {
        return Ok(None);
    };
    let (player, legacy) = decode_player(&json)?;
    let revision = if legacy {
        save_player_if_revision(storage_url, account, revision, &player)?
    } else {
        revision
    };
    Ok(Some(LoadedPlayer { player, revision }))
}

pub(super) fn soft_delete_character(
    storage_url: &str,
    account: &str,
    name: &str,
    expected_revision: i64,
) -> Result<super::CharacterDeleteOutcome> {
    let mut connection = connect(storage_url)?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let row: Option<(i64, i64)> = tx
        .query_row(
            "SELECT revision, deleted FROM characters WHERE account = ?1 AND name = ?2",
            params![account, name],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let outcome = match row {
        None => super::CharacterDeleteOutcome::Missing,
        Some((_, deleted)) if deleted != 0 => super::CharacterDeleteOutcome::Missing,
        Some((revision, _)) if revision != expected_revision => {
            super::CharacterDeleteOutcome::Stale
        }
        Some((revision, _)) => {
            let next = revision.checked_add(1).context("player revision overflow")?;
            tx.execute(
                "UPDATE characters SET deleted = 1, revision = ?3 WHERE account = ?1 AND name = ?2",
                params![account, name, next],
            )?;
            super::CharacterDeleteOutcome::Deleted
        }
    };
    tx.commit()?;
    Ok(outcome)
}

fn current_revision(connection: &Connection, account: &str, name: &str) -> Result<i64> {
    Ok(connection
        .query_row(
            "SELECT revision FROM characters WHERE account = ?1 AND name = ?2",
            params![account, name],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(-1))
}

fn next_revision(current: i64, expected: i64) -> Result<i64> {
    current
        .max(expected)
        .checked_add(1)
        .context("player revision overflow")
}

fn write_player(
    tx: &Transaction<'_>,
    account: &str,
    player: &PlayerState,
    json: &str,
    revision: i64,
) -> Result<()> {
    tx.execute(
        "INSERT INTO characters (account, name, data, revision, deleted)
         VALUES (?1, ?2, ?3, ?4, 0)
         ON CONFLICT(account, name) DO UPDATE SET
           data = excluded.data, revision = excluded.revision, deleted = 0",
        params![account, player.name, json, revision],
    )?;
    tx.execute(
        "INSERT INTO active_names (folded_name, account, name) VALUES (?1, ?2, ?3)
         ON CONFLICT(folded_name) DO UPDATE SET
           account = excluded.account, name = excluded.name",
        params![player.name.to_ascii_lowercase(), account, player.name],
    )?;
    Ok(())
}

#[cfg(any(test, feature = "test-world-harness"))]
pub(super) fn save_player(storage_url: &str, account: &str, player: &PlayerState) -> Result<()> {
    let json = encode_player(player)?;
    let mut connection = connect(storage_url)?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let revision = next_revision(current_revision(&tx, account, &player.name)?, -1)?;
    write_player(&tx, account, player, &json, revision)?;
    tx.commit()?;
    Ok(())
}

pub(super) fn save_player_if_revision(
    storage_url: &str,
    account: &str,
    expected_revision: i64,
    player: &PlayerState,
) -> Result<i64> {
    let json = encode_player(player)?;
    let mut connection = connect(storage_url)?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // The direct write is monotonic, not an equality-rejecting CAS: the
    // process-authoritative snapshot must advance past either revision.
    let revision = next_revision(
        current_revision(&tx, account, &player.name)?,
        expected_revision,
    )?;
    write_player(&tx, account, player, &json, revision)?;
    tx.commit()?;
    Ok(revision)
}

pub(super) fn mirror_player_snapshot(
    storage_url: &str,
    account: &str,
    revision_hint: i64,
    player: &PlayerState,
) -> Result<i64> {
    let json = encode_player(player)?;
    let mut connection = connect(storage_url)?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = current_revision(&tx, account, &player.name)?;
    if current > revision_hint {
        return Ok(current);
    }
    let revision = next_revision(current, revision_hint)?;
    write_player(&tx, account, player, &json, revision)?;
    tx.commit()?;
    Ok(revision)
}

pub(super) fn load_guild_registry(storage_url: &str) -> Result<LoadedGuildRegistry> {
    let connection = connect(storage_url)?;
    let row = connection
        .query_row(
            "SELECT data, revision FROM guild_registry WHERE id = 1",
            [],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
        )
        .optional()?;
    let Some((json, revision)) = row else {
        return Ok(LoadedGuildRegistry {
            registry: crate::guild::GuildRegistry::new(),
            revision: 0,
        });
    };
    if revision < 0 {
        bail!("invalid guild registry revision {revision}");
    }
    Ok(LoadedGuildRegistry {
        registry: decode_guild_registry(&json)?,
        revision,
    })
}

pub(super) fn mirror_guild_registry_snapshot(
    storage_url: &str,
    revision_hint: i64,
    registry: &crate::guild::GuildRegistry,
) -> Result<i64> {
    let json = encode_guild_registry(registry)?;
    let mut connection = connect(storage_url)?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = tx
        .query_row(
            "SELECT revision FROM guild_registry WHERE id = 1",
            [],
            |row| row.get::<_, i64>(0),
        )
        .optional()?
        .unwrap_or(-1);
    if current > revision_hint {
        return Ok(current);
    }
    let revision = next_revision(current, revision_hint)?;
    tx.execute(
        "INSERT INTO guild_registry (id, data, revision) VALUES (1, ?1, ?2)
         ON CONFLICT(id) DO UPDATE SET data = excluded.data, revision = excluded.revision",
        params![json, revision],
    )?;
    tx.commit()?;
    Ok(revision)
}

pub(super) fn save_players_if_revisions(
    storage_url: &str,
    players: &[(&str, i64, &PlayerState)],
) -> Result<Vec<i64>> {
    let mut identities = HashSet::with_capacity(players.len());
    let mut encoded = Vec::with_capacity(players.len());
    for (account, expected, player) in players {
        if account.trim().is_empty() || player.name.trim().is_empty() || *expected < 0 {
            bail!("invalid atomic player save row");
        }
        if !identities.insert(((*account).to_string(), player.name.clone())) {
            bail!(
                "atomic player save contains duplicate account '{}' character '{}'",
                account,
                player.name
            );
        }
        encoded.push(encode_player(player)?);
    }
    let mut connection = connect(storage_url)?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut revisions = Vec::with_capacity(players.len());
    for ((account, expected, player), json) in players.iter().zip(encoded.iter()) {
        let revision = next_revision(current_revision(&tx, account, &player.name)?, *expected)?;
        write_player(&tx, account, player, json, revision)?;
        revisions.push(revision);
    }
    tx.commit()?;
    Ok(revisions)
}

pub(super) fn rename_player_and_partner_if_revisions(
    storage_url: &str,
    actor_account: &str,
    actor_old_name: &str,
    actor_expected_revision: i64,
    actor: &PlayerState,
    partner: Option<(&str, i64, &PlayerState)>,
) -> Result<(i64, Option<i64>)> {
    let actor_json = encode_player(actor)?;
    let partner_json = partner
        .as_ref()
        .map(|(_, _, player)| encode_player(player))
        .transpose()?;
    let mut connection = connect(storage_url)?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let actor_revision = next_revision(
        current_revision(&tx, actor_account, actor_old_name)?,
        actor_expected_revision,
    )?;
    let partner_revision = if let (Some((account, expected, player)), Some(json)) =
        (partner, partner_json.as_deref())
    {
        let revision = next_revision(current_revision(&tx, account, &player.name)?, expected)?;
        write_player(&tx, account, player, json, revision)?;
        Some(revision)
    } else {
        None
    };
    tx.execute(
        "DELETE FROM characters WHERE account = ?1 AND name = ?2",
        params![actor_account, actor_old_name],
    )?;
    tx.execute(
        "DELETE FROM active_names WHERE folded_name = ?1",
        [actor_old_name.to_ascii_lowercase()],
    )?;
    write_player(&tx, actor_account, actor, &actor_json, actor_revision)?;
    tx.commit()?;
    Ok((actor_revision, partner_revision))
}

pub(super) fn enqueue_restores(storage_url: &str, names: &[String]) -> Result<()> {
    let mut connection = connect(storage_url)?;
    if names.is_empty() {
        return Ok(());
    }
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for name in names {
        tx.execute("INSERT INTO restore_commands (name) VALUES (?1)", [name])?;
    }
    tx.commit()?;
    Ok(())
}

pub(super) fn save_player_and_enqueue_restores_if_revision(
    storage_url: &str,
    account: &str,
    expected_revision: i64,
    player: &PlayerState,
    names: &[String],
) -> Result<i64> {
    let json = encode_player(player)?;
    let mut connection = connect(storage_url)?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let revision = next_revision(
        current_revision(&tx, account, &player.name)?,
        expected_revision,
    )?;
    write_player(&tx, account, player, &json, revision)?;
    for name in names {
        tx.execute("INSERT INTO restore_commands (name) VALUES (?1)", [name])?;
    }
    tx.commit()?;
    Ok(revision)
}

pub(super) fn drain_character_commands(storage_url: &str) -> Result<CharacterCommandDrain> {
    let mut connection = connect(storage_url)?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let names = {
        let mut statement = tx.prepare("SELECT name FROM restore_commands ORDER BY id")?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    tx.execute("DELETE FROM restore_commands", [])?;
    let mut report = CharacterCommandDrain::default();
    for name in names {
        let candidates = {
            let mut statement = tx.prepare(
                "SELECT account, name, data, revision FROM characters WHERE deleted <> 0",
            )?;
            let rows = statement
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        let mut matches = Vec::new();
        for (account, key_name, json, revision) in candidates {
            if decode_player(&json)?.0.name == name {
                matches.push((account, key_name, revision));
            }
        }
        if matches.len() > 1 {
            tx.execute("INSERT INTO restore_commands (name) VALUES (?1)", [&name])?;
            report.ambiguous += 1;
            continue;
        }
        if let Some((account, key_name, revision)) = matches.first() {
            tx.execute(
                "UPDATE characters SET deleted = 0, revision = ?3 WHERE account = ?1 AND name = ?2",
                params![account, key_name, revision.saturating_add(1)],
            )?;
        }
        report.completed += 1;
    }
    tx.commit()?;
    Ok(report)
}

pub(super) fn insert_source_character(
    storage_url: &str,
    account: &str,
    player: PlayerState,
) -> Result<SourceCharacterCreationOutcome> {
    let json = encode_player(&player)?;
    let mut connection = connect(storage_url)?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let name_taken: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM active_names WHERE folded_name = ?1)",
        [player.name.to_ascii_lowercase()],
        |row| row.get(0),
    )?;
    let row_taken: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM characters WHERE account = ?1 AND name = ?2)",
        params![account, player.name],
        |row| row.get(0),
    )?;
    if name_taken || row_taken {
        return Ok(SourceCharacterCreationOutcome::RejectedNameOccupied);
    }
    write_player(&tx, account, &player, &json, 0)?;
    tx.commit()?;
    Ok(SourceCharacterCreationOutcome::Created(LoadedPlayer {
        player,
        revision: 0,
    }))
}

pub(super) fn append_reward_ledger(
    storage_url: &str,
    entries: &[crate::rewards::ledger::RewardLedgerEntry],
) -> Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    let mut connection = connect(storage_url)?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for entry in entries {
        entry.validate()?;
        tx.execute(
            "INSERT INTO reward_ledger
                (at_unix_ms, account, character, source, day, gold, numen, item_gold, items)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                i64::try_from(entry.at_unix_ms).unwrap_or(i64::MAX),
                entry.account,
                entry.character,
                entry.source,
                entry.day,
                entry.gold,
                entry.numen,
                entry.item_gold,
                entry.items_text(),
            ],
        )?;
    }
    tx.commit()?;
    Ok(())
}

#[cfg_attr(not(test), allow(dead_code))]
fn ledger_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<(i64, i64, [String; 3], i32, [i64; 3], String)> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        [row.get(2)?, row.get(3)?, row.get(4)?],
        row.get(5)?,
        [row.get(6)?, row.get(7)?, row.get(8)?],
        row.get(9)?,
    ))
}

/// Newest first, at most `limit` rows; `character` empty means every row.
#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn reward_ledger(
    storage_url: &str,
    character: &str,
    limit: usize,
) -> Result<Vec<crate::rewards::ledger::RewardLedgerEntry>> {
    let connection = connect(storage_url)?;
    let mut statement = connection.prepare(
        "SELECT id, at_unix_ms, account, character, source, day, gold, numen, item_gold, items
         FROM reward_ledger WHERE (?1 = '' OR character = ?1) ORDER BY id DESC LIMIT ?2",
    )?;
    let rows = statement.query_map(
        params![character, i64::try_from(limit).unwrap_or(i64::MAX)],
        ledger_row,
    )?;
    let mut entries = Vec::new();
    for row in rows {
        let (id, at, [account, character, source], day, [gold, numen, item_gold], items) = row?;
        entries.push(crate::rewards::ledger::RewardLedgerEntry {
            id,
            at_unix_ms: u64::try_from(at).unwrap_or_default(),
            account,
            character,
            source,
            day,
            gold,
            numen,
            item_gold,
            items: crate::rewards::ledger::RewardLedgerEntry::parse_items(&items)?,
        });
    }
    Ok(entries)
}

/// `(account, character)` of every 活跃度 chest claim on `day`.
pub(super) fn reward_chest_claimers(storage_url: &str, day: i32) -> Result<Vec<(String, String)>> {
    let connection = connect(storage_url)?;
    let mut statement = connection.prepare(
        "SELECT DISTINCT account, character FROM reward_ledger
         WHERE day = ?1 AND source LIKE 'activity_chest%'",
    )?;
    let rows = statement.query_map([day], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}
