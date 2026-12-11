//! `data/items/equipment_inlay.json`: versioned single-attribute gem inlay rules.
use std::collections::HashSet;
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use rand::Rng;
use serde::Deserialize;
use xlqy3_shared::equipment_progression::InlayStat;

use crate::items::ItemCatalogue;

pub(crate) const PATH: &str = "items/equipment_inlay.json";
const FORMAT: &str = "xlqy-equipment-inlay";
const SCHEMA_VERSION: u32 = 1;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Declaration {
    format: String,
    schema_version: u32,
    #[allow(dead_code)]
    provenance: String,
    stats: Vec<DeclaredInlayStat>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeclaredInlayStat {
    stat: String,
    gem: String,
    legacy_scroll: String,
    tier: u8,
    base_cost: u32,
    value_per_stack: i32,
    weight: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InlayStatRule {
    pub(crate) stat: InlayStat,
    pub(crate) gem: String,
    pub(crate) legacy_scroll: String,
    pub(crate) tier: u8,
    pub(crate) base_cost: u32,
    pub(crate) value_per_stack: i32,
    pub(crate) weight: u32,
}

impl InlayStatRule {
    /// Exponential gem cost for the next stack: `base_cost * 2^current_stacks`.
    pub(crate) fn next_cost(&self, current_stacks: u16) -> u32 {
        match 1_u32.checked_shl(u32::from(current_stacks)) {
            Some(multiplier) => self.base_cost.saturating_mul(multiplier),
            None => u32::MAX,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct InlayRules {
    pub(crate) stats: Vec<InlayStatRule>,
    pub(crate) total_weight: u32,
}

impl InlayRules {
    pub(crate) fn load(data_root: &Path, items: &ItemCatalogue) -> Result<Self> {
        let path = data_root.join(PATH);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read inlay declaration {}", path.display()))?;
        let declaration: Declaration = serde_json::from_slice(&raw)
            .with_context(|| format!("parse inlay declaration {}", path.display()))?;
        build(declaration, Some(items))
    }

    /// Parse the checked-in `data/items/equipment_inlay.json` once for static
    /// lookups (DB migration and `RewardEntry::RandomInlayGem`).
    pub(crate) fn embedded() -> &'static Self {
        static EMBEDDED: std::sync::OnceLock<InlayRules> = std::sync::OnceLock::new();
        EMBEDDED.get_or_init(|| {
            let declaration: Declaration = serde_json::from_str(include_str!(
                "../../../../../data/items/equipment_inlay.json"
            ))
            .expect("embedded equipment_inlay.json must parse");
            build(declaration, None).expect("embedded equipment_inlay.json must validate")
        })
    }

    pub(crate) fn rule_for(&self, stat: InlayStat) -> Option<&InlayStatRule> {
        self.stats.iter().find(|rule| rule.stat == stat)
    }

    pub(crate) fn legacy_scroll_gem(&self, scroll_name: &str) -> Option<&str> {
        self.stats
            .iter()
            .find(|rule| rule.legacy_scroll == scroll_name)
            .map(|rule| rule.gem.as_str())
    }

    pub(crate) fn roll_random_gem<R: Rng + ?Sized>(&self, rng: &mut R) -> Option<&str> {
        if self.total_weight == 0 || self.stats.is_empty() {
            return None;
        }
        let mut pick = rng.gen_range(0..self.total_weight);
        for rule in &self.stats {
            if pick < rule.weight {
                return Some(rule.gem.as_str());
            }
            pick -= rule.weight;
        }
        self.stats.last().map(|rule| rule.gem.as_str())
    }
}

fn build(declaration: Declaration, items: Option<&ItemCatalogue>) -> Result<InlayRules> {
    ensure!(
        declaration.format == FORMAT,
        "unexpected inlay format '{}'",
        declaration.format
    );
    ensure!(
        declaration.schema_version == SCHEMA_VERSION,
        "unexpected inlay schema_version {}",
        declaration.schema_version
    );
    ensure!(
        declaration.stats.len() == InlayStat::ALL.len(),
        "expected {} inlay stats, got {}",
        InlayStat::ALL.len(),
        declaration.stats.len()
    );

    let mut seen_stats = HashSet::new();
    let mut seen_gems = HashSet::new();
    let mut stats = Vec::with_capacity(declaration.stats.len());
    let mut total_weight = 0_u32;

    for row in declaration.stats {
        let Some(stat) = InlayStat::from_key(&row.stat) else {
            bail!("unknown inlay stat '{}'", row.stat);
        };
        ensure!(
            seen_stats.insert(stat),
            "duplicate inlay stat '{}'",
            row.stat
        );
        ensure!(
            seen_gems.insert(row.gem.clone()),
            "duplicate inlay gem '{}'",
            row.gem
        );
        if let Some(items) = items {
            ensure!(
                items.definition(&row.gem).is_some(),
                "inlay gem '{}' missing from item catalogue",
                row.gem
            );
        }
        ensure!(
            (1..=5).contains(&row.tier),
            "inlay tier {} out of 1..=5 for '{}'",
            row.tier,
            row.stat
        );
        ensure!(
            row.base_cost > 0,
            "inlay base_cost must be positive for '{}'",
            row.stat
        );
        ensure!(
            row.value_per_stack > 0,
            "inlay value_per_stack must be positive for '{}'",
            row.stat
        );
        ensure!(
            row.weight > 0,
            "inlay weight must be positive for '{}'",
            row.stat
        );
        total_weight = total_weight
            .checked_add(row.weight)
            .context("inlay weight sum overflow")?;
        stats.push(InlayStatRule {
            stat,
            gem: row.gem,
            legacy_scroll: row.legacy_scroll,
            tier: row.tier,
            base_cost: row.base_cost,
            value_per_stack: row.value_per_stack,
            weight: row.weight,
        });
    }

    Ok(InlayRules {
        stats,
        total_weight,
    })
}
