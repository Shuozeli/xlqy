//! What one 强化 costs, how often it succeeds and what a failure loses
//! (`data/items/enhancement_rules.json`).
//!
//! The table of the original stays in `crafting.json`. With it a set of eight
//! pieces took a main player 300 days to +8 and more than twenty years to
//! +12, while the maps of 华中 are made for +8 to +16
//! (docs/design/core-gameplay-review.md).
use std::path::Path;

use anyhow::{ensure, Context, Result};
use serde::Deserialize;

use super::{EquipmentEnhancementRule, SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP};

#[cfg(test)]
const PATH: &str = "items/enhancement_rules.json";
const FORMAT: &str = "xlqy-enhancement-rules";
const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EnhancementRulesFile {
    pub(crate) format: String,
    pub(crate) schema_version: u32,
    pub(crate) rules_by_star: Vec<EquipmentEnhancementRule>,
}

pub(super) fn load(data_root: &Path) -> Result<Vec<EquipmentEnhancementRule>> {
    let path = data_root.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
    let raw = std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
    let file = crate::world_tables_fbs::crafting::decode_enhancement_rules(&raw)
        .with_context(|| format!("decode {}", path.display()))?;
    validate(file).with_context(|| format!("load {}", path.display()))
}

#[cfg(test)]
fn parse(raw: &[u8]) -> Result<Vec<EquipmentEnhancementRule>> {
    let file: EnhancementRulesFile = serde_json::from_slice(raw)?;
    validate(file)
}

fn validate(file: EnhancementRulesFile) -> Result<Vec<EquipmentEnhancementRule>> {
    ensure!(
        file.format == FORMAT && file.schema_version == SCHEMA_VERSION,
        "unsupported enhancement rules"
    );
    ensure!(
        file.rules_by_star.len() == usize::from(SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP),
        "enhancement rules need a row for every star below {SOURCE_EQUIPMENT_ENHANCEMENT_STAR_CAP}"
    );
    for (star, rule) in file.rules_by_star.iter().enumerate() {
        ensure!(
            usize::from(rule.star) == star
                && rule.gold_factor >= 0
                && rule.numen_factor >= 0
                && rule.gem_quantity > 0
                && (1..=100).contains(&rule.success_percent)
                && rule.failure_regress <= rule.star,
            "enhancement rule of star {star} is malformed"
        );
    }
    Ok(file.rules_by_star)
}

#[cfg(test)]
#[path = "enhancement_rules_tests.rs"]
mod tests;
