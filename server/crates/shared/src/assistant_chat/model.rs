use serde::{Deserialize, Serialize};

/// Source Memo lines are ordered; blank lines must not be removed or deduplicated.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub enabled: bool,
    pub channel: u8,
    pub interval_seconds: u32,
    pub lines: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            channel: crate::chat_channel::WORLD,
            interval_seconds: 60,
            lines: vec![],
        }
    }
}
