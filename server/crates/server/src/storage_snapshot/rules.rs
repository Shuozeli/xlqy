//! `data/operations/saving.json`: how long a save may take.

use std::path::Path;
use std::time::Duration;

use anyhow::{ensure, Context, Result};
use serde::Deserialize;

pub(crate) const PATH: &str = "operations/saving.json";
const FORMAT: &str = "xlqy-saving";
const VERSION: u32 = 1;
/// Not in the file: a server from before it would not start with one more
/// field, and going back to it must stay possible.
const REST_AFTER: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavingFile {
    format: String,
    version: u32,
    write_limit_ms: u64,
    stop_limit_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SavingRules {
    /// A write that takes longer has failed. Above the busy timeout of the
    /// database, which waits for another program that holds it.
    pub(crate) write_limit: Duration,
    /// How long a server whose saving failed tells its players before it
    /// ends.
    pub(crate) stop_limit: Duration,
    /// After this time without a save the database is closed until the next.
    pub(crate) rest_after: Duration,
}

impl SavingRules {
    pub(crate) fn load(data_root: &Path) -> Result<Self> {
        let path = data_root.join(PATH);
        let bytes = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        Self::parse(&bytes).with_context(|| format!("in {}", path.display()))
    }

    fn parse(bytes: &[u8]) -> Result<Self> {
        let file: SavingFile = serde_json::from_slice(bytes)?;
        ensure!(
            file.format == FORMAT && file.version == VERSION,
            "unknown format {} {}",
            file.format,
            file.version
        );
        ensure!(
            file.write_limit_ms > 0 && file.stop_limit_ms > 0,
            "the limits must be above 0"
        );
        Ok(Self {
            write_limit: Duration::from_millis(file.write_limit_ms),
            stop_limit: Duration::from_millis(file.stop_limit_ms),
            rest_after: REST_AFTER,
        })
    }
}

impl Default for SavingRules {
    /// The rules the game ships with, for worlds built without a data folder.
    fn default() -> Self {
        Self::parse(include_bytes!("../../../../../data/operations/saving.json"))
            .expect("data/operations/saving.json")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_limit_leaves_time_for_the_busy_timeout() {
        // Act
        let rules = SavingRules::default();

        // Assert
        assert!(rules.write_limit > engine_persist::sqlite::BUSY_TIMEOUT);
    }

    #[test]
    fn a_limit_of_nothing_is_refused() {
        // Arrange
        let file = br#"{"format":"xlqy-saving","version":1,"write_limit_ms":0,"stop_limit_ms":1}"#;

        // Act
        let rules = SavingRules::parse(file);

        // Assert
        assert!(rules.is_err());
    }
}
