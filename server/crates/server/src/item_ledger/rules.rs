//! `data/operations/item_ledger.json`: how long the ledger is kept.

use std::path::Path;
use std::time::Duration;

use anyhow::{ensure, Context, Result};
use serde::Deserialize;

pub(crate) const PATH: &str = "operations/item_ledger.json";
const FORMAT: &str = "xlqy-item-ledger";
const VERSION: u32 = 1;
const DAY_MS: u64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LedgerRules {
    pub(super) format: String,
    pub(super) version: u32,
    /// Entries, and characters that are gone, are deleted after this.
    pub(crate) keep_days: u32,
    /// Equal entries of this time become one.
    pub(crate) merge_seconds: u32,
    pub(crate) write_every_ms: u32,
    /// Saves that may wait for the ledger. One more is lost, not waited for.
    pub(crate) waiting_saves: usize,
    pub(crate) delete_at_once: u32,
    pub(crate) delete_every_seconds: u32,
}

impl LedgerRules {
    pub(crate) fn load(data_root: &Path) -> Result<Self> {
        let path = data_root.join(PATH);
        let bytes = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        Self::parse(&bytes).with_context(|| format!("in {}", path.display()))
    }

    fn parse(bytes: &[u8]) -> Result<Self> {
        let rules: Self = serde_json::from_slice(bytes)?;
        ensure!(
            rules.format == FORMAT && rules.version == VERSION,
            "unknown format {} {}",
            rules.format,
            rules.version
        );
        ensure!(
            rules.keep_days > 0
                && rules.merge_seconds > 0
                && rules.write_every_ms > 0
                && rules.waiting_saves > 0
                && rules.delete_at_once > 0
                && rules.delete_every_seconds > 0,
            "every number must be above 0"
        );
        Ok(rules)
    }

    pub(super) fn keep_ms(&self) -> u64 {
        u64::from(self.keep_days) * DAY_MS
    }

    pub(super) fn write_every(&self) -> Duration {
        Duration::from_millis(self.write_every_ms.into())
    }

    pub(super) fn delete_every(&self) -> Duration {
        Duration::from_secs(self.delete_every_seconds.into())
    }
}

impl Default for LedgerRules {
    /// The rules the game ships with.
    fn default() -> Self {
        Self::parse(include_bytes!(
            "../../../../../data/operations/item_ledger.json"
        ))
        .expect("data/operations/item_ledger.json")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ledger_is_kept_for_ninety_days() {
        // Act
        let rules = LedgerRules::default();

        // Assert
        assert_eq!(rules.keep_days, 90);
    }

    #[test]
    fn a_ledger_that_keeps_nothing_is_refused() {
        // Arrange
        let shipped = include_str!("../../../../../data/operations/item_ledger.json");
        let file = shipped.replace("\"keep_days\": 90", "\"keep_days\": 0");

        // Act
        let rules = LedgerRules::parse(file.as_bytes());

        // Assert
        assert!(rules.is_err());
    }
}
