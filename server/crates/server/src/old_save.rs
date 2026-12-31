//! A 3.0 server does not take over a save made before 3.0 by accident.
//!
//! 3.0 is a new start: it carries neither the old characters nor the old
//! economy (`docs/design/xlqy-3.0-overhaul.md`). Opening an old save would
//! convert it, and the older server could not read it any more. So the
//! program looks first, and stops unless the operator asked for the upgrade.

use anyhow::{bail, Context, Result};
use rusqlite::{Connection, OpenFlags};

/// The first version of the save file that only 3.0 writes.
const FIRST_V3_SCHEMA: i64 = 4;

/// Fails when `storage_url` names a save with characters from before 3.0 and
/// `upgrade` is off. It only reads; a save that is not there yet is fine.
pub fn check(storage_url: &str, upgrade: bool) -> Result<()> {
    if upgrade || !engine_persist::sqlite::handles(storage_url) {
        // Another kind of address is refused when the save is opened.
        return Ok(());
    }
    let path = engine_persist::sqlite::file_path(storage_url)?;
    if !path.exists() {
        return Ok(());
    }
    let connection = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .context("look at the version of the save")?;
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    // 0 is a file without tables.
    if version == 0 || version >= FIRST_V3_SCHEMA {
        return Ok(());
    }
    let characters: i64 =
        connection.query_row("SELECT COUNT(*) FROM characters", [], |row| row.get(0))?;
    if characters == 0 {
        return Ok(());
    }
    bail!(
        "this save was made before XLQY 3.0 (version {version}, {characters} characters) and was \
         not changed. Start 3.0 with a new save file, or pass --upgrade-save \
         (XLQY_UPGRADE_SAVE=true) to convert this one. After that an older server cannot open \
         it, so make a copy first"
    )
}

#[cfg(test)]
#[path = "old_save_tests.rs"]
mod tests;
