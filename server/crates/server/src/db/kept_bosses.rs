//! The world bosses in the save ([`crate::v3_service::kept_bosses`]), one row
//! each and one for the wave of the rare ones.
//!
//! The table is not part of a save version, like that of the teams
//! ([`super::kept_teams`]).

use anyhow::{Context, Result};
use rusqlite::{params, Connection, Transaction};

use super::local_sqlite::connect;
use crate::v3_service::kept_bosses::{KeptBoss, KeptBosses};

const TABLE: &str = "CREATE TABLE IF NOT EXISTS kept_bosses (
    id TEXT NOT NULL PRIMARY KEY,
    alive INTEGER NOT NULL,
    x INTEGER NOT NULL,
    y INTEGER NOT NULL,
    due_ms INTEGER NOT NULL,
    saved_at_ms INTEGER NOT NULL
) WITHOUT ROWID;";

/// The row whose `due_ms` is the next wave.
const WAVE: &str = "rare wave";

/// Put `kept` in the place of what is there.
pub(super) fn write(tx: &Transaction<'_>, kept: &KeptBosses) -> Result<()> {
    make_table(tx)?;
    tx.execute("DELETE FROM kept_bosses", [])?;
    let mut insert = tx.prepare("INSERT INTO kept_bosses VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
    let time = |ms: u64| i64::try_from(ms).unwrap_or(i64::MAX);
    let saved_at = time(kept.saved_at_ms);
    for boss in &kept.bosses {
        let [x, y] = boss.coord;
        insert.execute(params![boss.id, boss.alive, x, y, time(boss.due_ms), saved_at])?;
    }
    if let Some(due) = kept.rare_wave_ms {
        insert.execute(params![WAVE, false, 0, 0, time(due), saved_at])?;
    }
    Ok(())
}

pub(crate) fn load(storage_url: &str) -> Result<KeptBosses> {
    let connection = connect(storage_url)?;
    make_table(&connection)?;
    read(&connection).context("read the world bosses")
}

fn make_table(connection: &Connection) -> Result<()> {
    connection
        .execute_batch(TABLE)
        .context("add the world bosses to the save")
}

fn read(connection: &Connection) -> Result<KeptBosses> {
    let mut statement =
        connection.prepare("SELECT id, alive, x, y, due_ms, saved_at_ms FROM kept_bosses")?;
    let mut rows = statement.query([])?;
    let mut kept = KeptBosses::default();
    let time = |ms: i64| u64::try_from(ms).unwrap_or(0);
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let due_ms = time(row.get(4)?);
        kept.saved_at_ms = time(row.get(5)?);
        if id == WAVE {
            kept.rare_wave_ms = Some(due_ms);
        } else {
            kept.bosses.push(KeptBoss {
                id,
                alive: row.get(1)?,
                coord: [row.get(2)?, row.get(3)?],
                due_ms,
            });
        }
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage_snapshot::{SnapshotBatch, V3Rows};

    fn write_bosses(url: &str, kept: &KeptBosses) {
        let batch = SnapshotBatch {
            v3: V3Rows {
                bosses: Some(kept.clone()),
                ..V3Rows::default()
            },
            ..SnapshotBatch::default()
        };
        crate::db::write_batch(url, &batch).unwrap();
    }

    #[test]
    fn the_newest_bosses_are_read_back_whole() {
        // Arrange
        let id = uuid::Uuid::new_v4();
        let directory = std::env::temp_dir().join(format!("xlqy3-bosses-{id}"));
        let url = format!("sqlite://{}", directory.join("save.sqlite3").display());
        crate::db::init_schema(&url).unwrap();
        let boss = |id: &str, alive, coord, due_ms| KeptBoss {
            id: id.into(),
            alive,
            coord,
            due_ms,
        };
        let old = KeptBosses {
            saved_at_ms: 1,
            rare_wave_ms: None,
            bosses: vec![boss("gone", true, [1, 2], 3)],
        };
        write_bosses(&url, &old);
        let new = KeptBosses {
            saved_at_ms: 88,
            rare_wave_ms: Some(99),
            bosses: vec![boss("a", true, [2_976, 6_864], 0), boss("b", false, [7, 8], 77)],
        };

        // Act
        write_bosses(&url, &new);
        let read = load(&url).unwrap();

        // Assert
        let _ = std::fs::remove_dir_all(&directory);
        assert_eq!(read, new);
    }
}
