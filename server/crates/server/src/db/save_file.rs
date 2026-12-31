//! The saver's own connection to the save.
//!
//! Opening the save, and folding its write-ahead log back in when it is
//! closed, costs several times what writing a batch does. So the saver keeps
//! its connection from one batch to the next while saves keep coming, and
//! gives it back when they stop ([`SaveFile::rest`]).
//!
//! Between two batches everything is as if it had been closed: the batch is
//! in the save itself and on the disk, and the log beside it is empty. So a
//! copy of the save alone stays complete. When another program has touched the
//! save meanwhile, the connection is opened anew and reads what is there now.

use std::path::Path;
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result};
use rusqlite::Connection;

use super::local_sqlite;
use crate::storage_snapshot::SnapshotBatch;

pub(crate) struct SaveFile {
    storage_url: String,
    open: Option<Open>,
}

struct Open {
    connection: Connection,
    /// How the save looked when this connection was done with it.
    left: Option<Looks>,
}

/// What tells one state of a file from another. Only checkpoints write to the
/// save, and the saver's are the only ones it expects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Looks {
    len: u64,
    modified: SystemTime,
    #[cfg(unix)]
    file: (u64, u64),
}

impl Looks {
    fn of(path: &Path) -> Option<Self> {
        let metadata = std::fs::metadata(path).ok()?;
        Some(Self {
            len: metadata.len(),
            modified: metadata.modified().ok()?,
            #[cfg(unix)]
            file: {
                use std::os::unix::fs::MetadataExt;
                (metadata.dev(), metadata.ino())
            },
        })
    }
}

impl SaveFile {
    pub(crate) fn new(storage_url: String) -> Self {
        Self {
            storage_url,
            open: None,
        }
    }

    /// Write `batch` whole or not at all. When this returns it is on the
    /// disk. After an error the connection is closed.
    pub(crate) fn write(&mut self, batch: &SnapshotBatch) -> Result<()> {
        crate::game_thread::may_block("the save database");
        let path = engine_persist::sqlite::file_path(&self.storage_url)?;
        let mut connection = match self.open.take() {
            Some(open) if open.left.is_some() && open.left == Looks::of(&path) => open.connection,
            touched => {
                if let Some(open) = touched {
                    tracing::warn!("another program touched the save; it is opened anew");
                    // What others wrote into the log goes where it belongs,
                    // also if the save was moved away.
                    empty_the_log(&open.connection);
                }
                local_sqlite::connect(&self.storage_url).context("open the database")?
            }
        };
        local_sqlite::write_batch(&mut connection, batch)?;
        if empty_the_log(&connection) {
            let left = Looks::of(&path);
            self.open = Some(Open { connection, left });
        }
        super::after_save(&self.storage_url, batch)
    }

    /// Close the connection; the next batch opens it again.
    pub(crate) fn rest(&mut self) {
        crate::game_thread::may_block("the save database");
        self.open = None;
    }

    #[cfg(test)]
    pub(super) fn is_open(&self) -> bool {
        self.open.is_some()
    }
}

/// Move the write-ahead log into the save and make it empty, as closing the
/// last connection does. While somebody reads the save, as much as possible
/// is moved and the rest stays for the next time: nobody waits. Returns
/// whether the connection is good for another batch.
fn empty_the_log(connection: &Connection) -> bool {
    let emptied = connection
        .busy_timeout(Duration::ZERO)
        .and_then(|()| {
            connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
                row.get::<_, bool>(0)
            })
        })
        .and_then(|_somebody_reads| {
            connection.busy_timeout(engine_persist::sqlite::BUSY_TIMEOUT)
        });
    if let Err(error) = &emptied {
        // The batch is in the log and on the disk; closing tries again.
        tracing::warn!(%error, "the write-ahead log could not be moved into the save");
    }
    emptied.is_ok()
}

#[cfg(test)]
#[path = "save_file_tests.rs"]
mod tests;
