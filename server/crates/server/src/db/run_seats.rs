//! The payers of dungeon runs who lost the connection
//! ([`crate::dungeon::run_seats`]), one row each.
//!
//! The table is not part of a save version, like that of the teams
//! ([`super::kept_teams`]).

use anyhow::{Context, Result};
use rusqlite::{params, Connection, Transaction};

use super::local_sqlite::connect;
use crate::dungeon::run_seats::RunSeat;

const TABLE: &str = "CREATE TABLE IF NOT EXISTS kept_run_seats (
    name TEXT NOT NULL,
    server INTEGER NOT NULL,
    kind TEXT NOT NULL,
    fee INTEGER NOT NULL
);";

/// Put `seats` in the place of what is there.
pub(super) fn write(tx: &Transaction<'_>, seats: &[RunSeat]) -> Result<()> {
    make_table(tx)?;
    tx.execute("DELETE FROM kept_run_seats", [])?;
    let mut insert = tx.prepare("INSERT INTO kept_run_seats VALUES (?1, ?2, ?3, ?4)")?;
    for seat in seats {
        // The number of a server is any 64 bits.
        let server = i64::from_ne_bytes(seat.server.to_ne_bytes());
        let fee = i64::try_from(seat.fee).unwrap_or(i64::MAX);
        insert.execute(params![seat.name, server, seat.kind, fee])?;
    }
    Ok(())
}

pub(crate) fn load(storage_url: &str) -> Result<Vec<RunSeat>> {
    let connection = connect(storage_url)?;
    make_table(&connection)?;
    read(&connection).context("read the places in dungeon runs")
}

fn make_table(connection: &Connection) -> Result<()> {
    connection
        .execute_batch(TABLE)
        .context("add the places in dungeon runs to the save")
}

fn read(connection: &Connection) -> Result<Vec<RunSeat>> {
    let mut statement =
        connection.prepare("SELECT name, server, kind, fee FROM kept_run_seats ORDER BY rowid")?;
    let seats = statement.query_map([], |row| {
        Ok(RunSeat {
            name: row.get(0)?,
            server: u64::from_ne_bytes(row.get::<_, i64>(1)?.to_ne_bytes()),
            kind: row.get(2)?,
            fee: u64::try_from(row.get::<_, i64>(3)?).unwrap_or(0),
        })
    })?;
    Ok(seats.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage_snapshot::SnapshotBatch;

    #[test]
    fn the_newest_places_are_read_back_whole() {
        // Arrange
        let id = uuid::Uuid::new_v4();
        let directory = std::env::temp_dir().join(format!("xlqy3-run-seats-{id}"));
        let url = format!("sqlite://{}", directory.join("save.sqlite3").display());
        crate::db::init_schema(&url).unwrap();
        let seat = |name: &str, server| RunSeat {
            name: name.into(),
            server,
            kind: crate::dungeon::TOWER_KIND.into(),
            fee: 50_000,
        };
        let write = |seats: &[RunSeat]| {
            let batch = SnapshotBatch {
                run_seats: Some(seats.to_vec()),
                ..SnapshotBatch::default()
            };
            crate::db::write_batch(&url, &batch).unwrap();
        };
        let before = load(&url).unwrap();
        write(&[seat("旧", 1)]);
        let newest = vec![seat("甲", u64::MAX), seat("乙", 7)];

        // Act
        write(&newest);
        let read = load(&url).unwrap();

        // Assert
        let _ = std::fs::remove_dir_all(&directory);
        assert!(before.is_empty());
        assert_eq!(read, newest);
    }
}
