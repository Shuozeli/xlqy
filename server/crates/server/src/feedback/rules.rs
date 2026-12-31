//! `data/operations/feedback.json`: how much feedback one account may send.

use std::path::Path;
use std::time::Duration;

use anyhow::{ensure, Context, Result};
use serde::Deserialize;

const PATH: &str = "operations/feedback.json";
const FORMAT: &str = "xlqy-feedback";
const VERSION: u32 = 1;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct FeedbackFile {
    format: String,
    version: u32,
    max_chars: usize,
    gap_seconds: u64,
    per_day: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FeedbackRules {
    /// The longest text; clients stop at 500 characters by themselves.
    pub(crate) max_chars: usize,
    /// The time between two of one account.
    pub(crate) gap: Duration,
    /// How many one account may send on a day (UTC+8).
    pub(crate) per_day: u32,
}

impl FeedbackRules {
    pub(crate) fn load(data_root: &Path) -> Result<Self> {
        let path = data_root.join(PATH);
        let bytes = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        Self::parse(&bytes).with_context(|| format!("in {}", path.display()))
    }

    fn parse(bytes: &[u8]) -> Result<Self> {
        let file: FeedbackFile = serde_json::from_slice(bytes)?;
        ensure!(
            file.format == FORMAT && file.version == VERSION,
            "unknown format {} {}",
            file.format,
            file.version
        );
        ensure!(
            (1..=5_000).contains(&file.max_chars),
            "max_chars must be 1 to 5000, not {}",
            file.max_chars
        );
        ensure!(file.per_day > 0, "per_day must be above 0");
        Ok(Self {
            max_chars: file.max_chars,
            gap: Duration::from_secs(file.gap_seconds),
            per_day: file.per_day,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_file_is_valid() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");

        // Act
        let rules = FeedbackRules::load(&data);

        // Assert
        assert!(rules.is_ok(), "{rules:?}");
    }

    #[test]
    fn a_file_that_lets_nobody_write_is_refused() {
        // Arrange
        let file = |chars: usize, per_day: u32| {
            format!(
                r#"{{"format":"xlqy-feedback","version":1,"max_chars":{chars},"gap_seconds":0,"per_day":{per_day}}}"#
            )
        };

        // Act
        let [good, no_text, none] = [(500, 1), (0, 1), (500, 0)]
            .map(|(chars, per_day)| FeedbackRules::parse(file(chars, per_day).as_bytes()));

        // Assert
        assert!(good.is_ok(), "{good:?}");
        assert!(no_text.is_err() && none.is_err());
    }
}
