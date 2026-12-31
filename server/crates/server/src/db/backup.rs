//! A copy of the running server's save, made before the admin tool changes
//! anything. Players go on playing meanwhile: SQLite copies one moment of
//! the save while others write.

#![cfg_attr(not(unix), allow(dead_code))]

use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};
use rusqlite::{Connection, OpenFlags};

/// The folder beside the save.
pub(crate) const FOLDER: &str = "admin-backups";
const PREFIX: &str = "before-admin-";
const ENDING: &str = ".sqlite3";
const UNFINISHED: &str = ".part";
/// More of them are kept than anybody makes in a day; the oldest go first.
const KEPT: usize = 10;

/// Copy the save. It is complete, checked and on the disk when this returns.
pub(crate) fn make(storage_url: &str, at_ms: i64) -> Result<PathBuf> {
    let connection = super::local_sqlite::connect(storage_url)?;
    let save = engine_persist::sqlite::file_path(storage_url)?;
    let folder = save
        .parent()
        .context("the save has no folder")?
        .join(FOLDER);
    private_folder(&folder)?;
    let at = chrono::DateTime::from_timestamp_millis(at_ms).context("the time of a backup")?;
    let name = format!("{PREFIX}{}{ENDING}", at.format("%Y%m%dT%H%M%S%3fZ"));
    let unfinished = folder.join(format!("{name}{UNFINISHED}"));
    let finished = folder.join(name);
    let copied = copy(&connection, &unfinished).and_then(|()| {
        ensure!(!finished.exists(), "a backup of this moment exists");
        std::fs::rename(&unfinished, &finished).context("name the backup")
    });
    if let Err(error) = copied {
        let _ = std::fs::remove_file(&unfinished);
        return Err(error);
    }
    forget_old(&folder)?;
    Ok(finished)
}

fn private_folder(folder: &Path) -> Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
        .create(folder)
        .with_context(|| format!("make the folder {}", folder.display()))
}

fn copy(connection: &Connection, to: &Path) -> Result<()> {
    let target = to.to_str().context("the path of the backup is not UTF-8")?;
    connection
        .execute("VACUUM INTO ?1", [target])
        .context("copy the save")?;
    #[cfg(unix)]
    std::fs::set_permissions(to, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    let copied = Connection::open_with_flags(to, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let check: String = copied.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
    ensure!(check == "ok", "the copy of the save is damaged: {check}");
    std::fs::File::open(to)?
        .sync_all()
        .context("write the backup to the disk")
}

/// Keep the newest [`KEPT`] and what the tool did not make.
fn forget_old(folder: &Path) -> Result<()> {
    let mut made = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        let name = path.file_name().and_then(|name| name.to_str());
        if name.is_some_and(|name| name.starts_with(PREFIX) && name.ends_with(ENDING)) {
            made.push(path);
        }
    }
    made.sort();
    for old in made.iter().rev().skip(KEPT) {
        std::fs::remove_file(old)
            .with_context(|| format!("remove the old backup {}", old.display()))?;
    }
    Ok(())
}
