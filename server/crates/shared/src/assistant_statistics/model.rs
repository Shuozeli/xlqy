use crate::models::AssistantStatistics;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssistantNamedCount {
    pub name: String,
    pub amount: u64,
}

/// Counters survive stopping, relogin, and server restart. Current EXP/numen
/// baselines and callback deadlines are connection runtime, not durable data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredAssistantStatistics {
    pub schema_version: u32,
    pub counters: AssistantStatistics,
}

impl Default for StoredAssistantStatistics {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            counters: AssistantStatistics::default(),
        }
    }
}

impl StoredAssistantStatistics {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.schema_version != SCHEMA_VERSION {
            return Err("unsupported assistant statistics version");
        }
        if self.counters.running_ms % 1_000 != 0 {
            return Err("source assistant runtime must use whole admitted callbacks");
        }
        for rows in [
            &self.counters.currencies,
            &self.counters.items_gained,
            &self.counters.items_consumed,
        ] {
            let mut seen = BTreeSet::new();
            for row in rows {
                if row.stable_id.trim().is_empty() || !seen.insert(&row.stable_id) {
                    return Err("invalid or duplicate assistant statistics identity");
                }
            }
        }
        for rows in [
            &self.counters.named_items,
            &self.counters.named_kills,
            &self.counters.named_uses,
        ] {
            let mut seen = BTreeSet::new();
            for row in rows {
                if row.name.trim().is_empty() || row.amount == 0 || !seen.insert(&row.name) {
                    return Err("invalid or duplicate assistant statistics name");
                }
            }
        }
        Ok(())
    }
}
