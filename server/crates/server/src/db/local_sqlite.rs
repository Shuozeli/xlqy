//! Durable, process-local storage: the server's only storage backend.

mod saves;

pub(super) use saves::{check_writable, write_batch};

use std::collections::{HashMap, HashSet};

use anyhow::{bail, Context, Result};
use engine_persist::sqlite::Schema;
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use xlqy3_shared::models::{CharBrief, PlayerState};

#[cfg(any(test, feature = "test-world-harness"))]
use super::encode_guild_registry;
use super::{
    decode_guild_registry, decode_player, encode_player, AccountRuntime, CharacterCommandDrain,
    LoadedGuildRegistry, LoadedPlayer, SourceCharacterCreationOutcome, Ties,
};

// Schema versions: 1 = accounts, characters, names, restore queue, guild
// registry; 2 (2026-11-19) = `reward_ledger`, the durable record of every
// grant of the rewards core (活跃度 chests, 签到, 满级经验转元神).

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

/// 3 (2026-12-19): adds `account_login_ips` mapping each account to the client
/// IPs it has logged in from (with first/last seen timestamps and login count).
const SCHEMA_V3: &str = "CREATE TABLE IF NOT EXISTS account_login_ips (
    account TEXT NOT NULL,
    ip TEXT NOT NULL,
    first_seen_ms INTEGER NOT NULL,
    last_seen_ms INTEGER NOT NULL,
    login_count INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (account, ip)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS account_login_ips_ip
    ON account_login_ips (ip, last_seen_ms DESC);
PRAGMA user_version = 3;";

/// 4 (2026-12-21): adds required `qq` contact column to `accounts` for
/// official-website independent registration (in-game registration disabled).
const SCHEMA_V4: &str = "ALTER TABLE accounts ADD COLUMN qq TEXT NOT NULL DEFAULT '';
CREATE INDEX IF NOT EXISTS accounts_qq ON accounts (qq);
PRAGMA user_version = 4;";

/// The game's schema: step `i` leads to version `i + 1`. The last one moves
/// the 3.0 records into the characters' rows.
pub(super) const SCHEMA: Schema = Schema {
    steps: &[
        SCHEMA_V1,
        SCHEMA_V2,
        SCHEMA_V3,
        SCHEMA_V4,
        crate::v3_store::SCHEMA_RECORD_IN_CHARACTER,
        super::gift_codes::SCHEMA,
    ],
};

pub(super) fn handles(storage_url: &str) -> bool {
    engine_persist::sqlite::handles(storage_url)
}

/// A storage URL left over from before Redis was removed is refused with a
/// message that says so. The URL itself is never echoed: it may carry a
/// password.
fn refuse_redis(storage_url: &str) -> Result<()> {
    if storage_url.starts_with("redis://") || storage_url.starts_with("rediss://") {
        bail!("Redis storage was removed; use a local SQLite storage URL (sqlite:/absolute/path/save.sqlite3)");
    }
    Ok(())
}

pub(super) fn connect(storage_url: &str) -> Result<Connection> {
    refuse_redis(storage_url)?;
    crate::game_thread::may_block("the save database");
    engine_persist::sqlite::connect(storage_url, &SCHEMA)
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
    if engine_persist::password::is_hash(&stored) {
        return Ok(engine_persist::password::verify(&stored, password));
    }
    if !plaintext_password_matches(&stored, password) {
        return Ok(false);
    }
    connection.execute(
        "UPDATE accounts SET password = ?2 WHERE account = ?1",
        params![account, engine_persist::password::hash(password)?],
    )?;
    Ok(true)
}

/// Account rows written before passwords were hashed hold the plaintext.
/// Compared in constant time; the caller then replaces the row with a hash.
fn plaintext_password_matches(stored: &str, password: &str) -> bool {
    let (a, b) = (stored.as_bytes(), password.as_bytes());
    let mut diff = a.len() ^ b.len();
    for (x, y) in a.iter().zip(b) {
        diff |= usize::from(x ^ y);
    }
    diff == 0
}

/// Create an account. Returns `false` when the account already exists.
pub(super) fn register_account(storage_url: &str, account: &str, password: &str) -> Result<bool> {
    register_account_with_qq(storage_url, account, password, "")
}

/// Create an account with a required QQ number (official website portal).
/// Returns `false` when the account already exists.
pub(super) fn register_account_with_qq(
    storage_url: &str,
    account: &str,
    password: &str,
    qq: &str,
) -> Result<bool> {
    let connection = connect(storage_url)?;
    let inserted = connection.execute(
        "INSERT OR IGNORE INTO accounts (account, password, qq) VALUES (?1, ?2, ?3)",
        params![account, engine_persist::password::hash(password)?, qq],
    )?;
    Ok(inserted == 1)
}

/// Strict login-only verification: NEVER auto-creates an unknown account.
pub(super) fn verify_account_existing_only(
    storage_url: &str,
    account: &str,
    password: &str,
) -> Result<super::VerifyExistingOutcome> {
    let connection = connect(storage_url)?;
    let row: Option<(String, String)> = connection
        .query_row(
            "SELECT password, qq FROM accounts WHERE account = ?1",
            [account],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((stored, qq)) = row else {
        return Ok(super::VerifyExistingOutcome::AccountNotFound);
    };
    if engine_persist::password::is_hash(&stored) {
        return Ok(if engine_persist::password::verify(&stored, password) {
            super::VerifyExistingOutcome::Authenticated { qq }
        } else {
            super::VerifyExistingOutcome::WrongPassword
        });
    }
    if !plaintext_password_matches(&stored, password) {
        return Ok(super::VerifyExistingOutcome::WrongPassword);
    }
    connection.execute(
        "UPDATE accounts SET password = ?2 WHERE account = ?1",
        params![account, engine_persist::password::hash(password)?],
    )?;
    Ok(super::VerifyExistingOutcome::Authenticated { qq })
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

/// Every active character together with its decoded `characters.v3` record (if any).
/// Single read-only SQLite scan; zero schema change.
pub(crate) fn active_players_with_v3(
    storage_url: &str,
) -> Result<Vec<(PlayerState, Option<crate::v3_store::V3PlayerRecord>)>> {
    let connection = connect(storage_url)?;
    let mut statement =
        connection.prepare("SELECT data, v3 FROM characters WHERE deleted = 0")?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut out = Vec::with_capacity(rows.len());
    for (data_json, v3_json) in rows {
        let (player, _) = decode_player(&data_json)?;
        let v3 = match v3_json.as_deref() {
            Some(raw) if !raw.trim().is_empty() => match crate::v3_store::decode(raw, &player.name)
            {
                Ok(rec) => Some(rec),
                Err(error) => {
                    tracing::warn!(
                        character = %player.name,
                        %error,
                        "ignoring malformed v3 record during ranking scan"
                    );
                    None
                }
            },
            _ => None,
        };
        out.push((player, v3));
    }
    out.sort_by(|left, right| left.0.name.cmp(&right.0.name));
    Ok(out)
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

/// Name, partner, master and apprentice of the active characters. A save from
/// before the envelope has its fields at the top.
const TIES: &str = "SELECT characters.name,
        COALESCE(json_extract(data, '$.player.partner'), json_extract(data, '$.partner'), '')
            AS partner,
        COALESCE(json_extract(data, '$.player.master'), json_extract(data, '$.master'), '')
            AS master,
        COALESCE(json_extract(data, '$.player.prentice'), json_extract(data, '$.prentice'), '')
            AS prentice,
        COALESCE(json_extract(data, '$.player.former_names'), '[]')
     FROM characters";

fn ties(row: &rusqlite::Row<'_>) -> rusqlite::Result<Ties> {
    Ok(Ties {
        name: row.get(0)?,
        partner: row.get(1)?,
        master: row.get(2)?,
        prentice: row.get(3)?,
        former_names: serde_json::from_str(&row.get::<_, String>(4)?).unwrap_or_default(),
    })
}

pub(super) fn ties_of(storage_url: &str, name: &str) -> Result<Option<Ties>> {
    let sql = format!(
        "{TIES} JOIN active_names
             ON active_names.account = characters.account
                AND active_names.name = characters.name
         WHERE active_names.folded_name = ?1 AND deleted = 0"
    );
    let found = connect(storage_url)?.query_row(&sql, [name.to_ascii_lowercase()], ties);
    Ok(found.optional()?)
}

pub(super) fn tied_to(storage_url: &str, name: &str) -> Result<Vec<Ties>> {
    let sql = format!("{TIES} WHERE deleted = 0 AND ?1 IN (partner, master, prentice)");
    let connection = connect(storage_url)?;
    let mut statement = connection.prepare(&sql)?;
    let found = statement.query_map([name], ties)?;
    Ok(found.collect::<rusqlite::Result<_>>()?)
}

pub(super) fn load_player_record(
    storage_url: &str,
    account: &str,
    name: &str,
) -> Result<Option<LoadedPlayer>> {
    let mut connection = connect(storage_url)?;
    loop {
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
        if !legacy {
            return Ok(Some(LoadedPlayer { player, revision }));
        }
        if let Some(revision) = replace_unchanged(&mut connection, account, revision, &player)? {
            return Ok(Some(LoadedPlayer { player, revision }));
        }
        // Somebody saved it meanwhile: this copy is old.
    }
}

/// Write `player` over the save it was read from. `None`: that save is not
/// there any more, and nothing was written.
pub(super) fn replace_unchanged(
    connection: &mut Connection,
    account: &str,
    read_revision: i64,
    player: &PlayerState,
) -> Result<Option<i64>> {
    let json = encode_player(player)?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if current_revision(&tx, account, &player.name)? != read_revision {
        return Ok(None);
    }
    let revision = next_revision(read_revision, read_revision)?;
    write_player(&tx, account, player, &json, revision)?;
    tx.commit()?;
    Ok(Some(revision))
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
            let next = revision
                .checked_add(1)
                .context("player revision overflow")?;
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

#[cfg(test)]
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

#[cfg(any(test, feature = "test-world-harness"))]
pub(super) fn mirror_guild_registry_snapshot(
    storage_url: &str,
    revision_hint: i64,
    registry: &crate::guild::GuildRegistry,
) -> Result<i64> {
    let json = encode_guild_registry(registry)?;
    let mut connection = connect(storage_url)?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let revision = write_guild_registry(&tx, revision_hint, &json)?;
    tx.commit()?;
    Ok(revision)
}

/// Save the guilds unless storage has a newer revision. Returns the revision
/// it has now.
fn write_guild_registry(tx: &Transaction<'_>, revision_hint: i64, json: &str) -> Result<i64> {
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

#[cfg(test)]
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

#[cfg(test)]
pub(super) fn append_reward_ledger(
    storage_url: &str,
    entries: &[crate::rewards::ledger::RewardLedgerEntry],
) -> Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    let mut connection = connect(storage_url)?;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    write_reward_ledger(&tx, entries)?;
    tx.commit()?;
    Ok(())
}

fn write_reward_ledger(
    tx: &Transaction<'_>,
    entries: &[crate::rewards::ledger::RewardLedgerEntry],
) -> Result<()> {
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
    Ok(())
}

#[cfg_attr(not(test), allow(dead_code))]
fn ledger_row(
    row: &rusqlite::Row<'_>,
) -> rusqlite::Result<(i64, i64, [String; 3], i32, [i64; 3], String)> {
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

/// Deletes the login addresses last used before `oldest_kept_ms`.
pub(super) fn forget_login_addresses(storage_url: &str, oldest_kept_ms: u64) -> Result<usize> {
    let connection = connect(storage_url)?;
    Ok(connection.execute(
        "DELETE FROM account_login_ips WHERE last_seen_ms < ?1",
        [i64::try_from(oldest_kept_ms).unwrap_or(i64::MAX)],
    )?)
}

/// Record one successful login from `ip` for `account` (O(1) upsert by PK).
pub(super) fn record_account_login_ip(
    storage_url: &str,
    account: &str,
    ip: &str,
    now_unix_ms: u64,
) -> Result<()> {
    let connection = connect(storage_url)?;
    let now_i64 = i64::try_from(now_unix_ms).unwrap_or(i64::MAX);
    connection.execute(
        "INSERT INTO account_login_ips (account, ip, first_seen_ms, last_seen_ms, login_count)
         VALUES (?1, ?2, ?3, ?3, 1)
         ON CONFLICT(account, ip) DO UPDATE SET
             last_seen_ms = excluded.last_seen_ms,
             login_count = login_count + 1",
        params![account, ip, now_i64],
    )?;
    Ok(())
}

/// Load all recorded login IPs for `account` from `account_login_ips`.
pub(super) fn load_account_login_ips(storage_url: &str, account: &str) -> Result<Vec<String>> {
    let connection = connect(storage_url)?;
    let mut statement =
        connection.prepare("SELECT ip FROM account_login_ips WHERE account = ?1")?;
    let rows = statement.query_map([account], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}
