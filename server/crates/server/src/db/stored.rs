//! Characters as they are stored, for the admin tool.

use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};
use xlqy3_shared::models::PlayerState;

use super::local_sqlite::connect;
use crate::v3_store::V3PlayerRecord;

/// A stored character with the texts it was read from.
pub(crate) struct Stored {
    pub player: PlayerState,
    pub record: Option<V3PlayerRecord>,
    pub revision: i64,
    pub record_json: Option<String>,
}

/// Account and name of every character that is not deleted.
pub(crate) fn characters(storage_url: &str) -> Result<Vec<(String, String)>> {
    let connection = connect(storage_url)?;
    let mut statement = connection
        .prepare("SELECT account, name FROM characters WHERE deleted = 0 ORDER BY name")?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A character as it is stored. Unlike a login this changes nothing.
pub(crate) fn load(storage_url: &str, account: &str, name: &str) -> Result<Option<Stored>> {
    let row = connect(storage_url)?
        .query_row(
            "SELECT data, revision, v3 FROM characters
             WHERE account = ?1 AND name = ?2 AND deleted = 0",
            params![account, name],
            |row| {
                let record: Option<String> = row.get(2)?;
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, record))
            },
        )
        .optional()?;
    let Some((json, revision, record_json)) = row else {
        return Ok(None);
    };
    let (player, _) = super::decode_player(&json).context("read the save")?;
    let record = record_json
        .as_deref()
        .map(|json| crate::v3_store::decode(json, name).map_err(anyhow::Error::msg))
        .transpose()
        .context("read the 3.0 record")?;
    Ok(Some(Stored {
        player,
        record,
        revision,
        record_json,
    }))
}

/// `player` as [`super::admin_log::OfflineSave::player_json`].
pub(crate) fn encode(player: &PlayerState) -> Result<String> {
    super::encode_player(player)
}
