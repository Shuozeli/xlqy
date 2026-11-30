//! `state/install.journal`: one open install transaction (design §4.5).
//!
//! Text, one line: `begin <build_seq> <manifest_sha256_hex>`. Written
//! durably before staging starts and removed after the state commit. Its
//! presence at start-up means the previous run died mid-transaction.

use std::fs;
use std::path::Path;

use anyhow::{ensure, Context, Result};
use xlqy_dist_core::{hex_hash, parse_hash, Hash};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Journal {
    pub build_seq: u64,
    pub manifest_sha256: Hash,
}

pub fn begin(path: &Path, journal: &Journal) -> Result<()> {
    let line = format!(
        "begin {} {}\n",
        journal.build_seq,
        hex_hash(&journal.manifest_sha256)
    );
    crate::fsutil::write_durable(path, line.as_bytes())
}

pub fn read(path: &Path) -> Result<Option<Journal>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).context("read install journal"),
    };
    let parts: Vec<&str> = text.split_whitespace().collect();
    ensure!(
        parts.len() == 3 && parts[0] == "begin",
        "malformed install journal"
    );
    Ok(Some(Journal {
        build_seq: parts[1].parse().context("journal build_seq")?,
        manifest_sha256: parse_hash(parts[2])?,
    }))
}

/// Close the transaction (after the state commit).
pub fn clear(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => {
            if let Some(parent) = path.parent() {
                crate::fsutil::sync_dir(parent);
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).context("remove install journal"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn journal_round_trips_and_clears() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("install.journal");
        let journal = Journal {
            build_seq: 42,
            manifest_sha256: [9; 32],
        };
        begin(&path, &journal).unwrap();

        // Act
        let read_back = read(&path).unwrap();
        clear(&path).unwrap();

        // Assert
        assert_eq!(read_back, Some(journal));
        assert_eq!(read(&path).unwrap(), None);
    }

    #[test]
    fn malformed_journal_is_an_error() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("install.journal");
        fs::write(&path, "begin nope").unwrap();

        // Act
        let result = read(&path);

        // Assert
        assert!(result.is_err());
    }
}
