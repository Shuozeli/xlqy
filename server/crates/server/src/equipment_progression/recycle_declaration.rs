//! `data/items/equipment_recycle.json`: versioned batch equipment recycle rules.
use std::collections::HashSet;
use std::path::Path;

use anyhow::{ensure, Context, Result};
use serde::Deserialize;

use crate::items::ItemCatalogue;

const FORMAT: &str = "xlqy-equipment-recycle";
const SCHEMA_VERSION: u32 = 1;
pub(crate) const PPM_SCALE: u32 = 1_000_000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Declaration {
    pub(crate) format: String,
    pub(crate) schema_version: u32,
    #[allow(dead_code)]
    pub(crate) provenance: String,
    pub(crate) daily_caps: RecycleDailyCaps,
    pub(crate) items: RecycleItems,
    pub(crate) classes: Vec<RecycleClassRule>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecycleDailyCaps {
    pub(crate) enhance_gem: u16,
    pub(crate) refine_stone: u16,
    pub(crate) inlay_gem: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecycleItems {
    pub(crate) enhance_gem: String,
    pub(crate) refine_stone: String,
    pub(crate) artifact_fragment: String,
    pub(crate) high_artifact_fragment: String,
    pub(crate) high_fragment_level: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecycleClassRule {
    pub(crate) item_class: i32,
    pub(crate) gold: u64,
    pub(crate) numen: u32,
    pub(crate) guaranteed_artifact_fragment: u16,
    pub(crate) enhance_gem_ppm: u32,
    pub(crate) refine_stone_ppm: u32,
    pub(crate) inlay_gem_ppm: u32,
    pub(crate) artifact_fragment_ppm: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RecycleRules {
    pub(crate) daily_caps: RecycleDailyCaps,
    pub(crate) items: RecycleItems,
    pub(crate) classes: Vec<RecycleClassRule>,
}

impl RecycleRules {
    pub(crate) fn load(data_root: &Path, items: &ItemCatalogue) -> Result<Self> {
        let path = data_root.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read recycle declaration {}", path.display()))?;
        let declaration = crate::world_tables_fbs::equipment::decode_equipment_recycle(&raw)
            .with_context(|| format!("decode recycle declaration {}", path.display()))?;
        build(declaration, items)
    }

    pub(crate) fn rule_for(&self, item_class: i32) -> Option<&RecycleClassRule> {
        self.classes
            .iter()
            .find(|rule| rule.item_class == item_class)
    }
}

fn build(declaration: Declaration, items: &ItemCatalogue) -> Result<RecycleRules> {
    ensure!(
        declaration.format == FORMAT,
        "unexpected recycle format '{}'",
        declaration.format
    );
    ensure!(
        declaration.schema_version == SCHEMA_VERSION,
        "unexpected recycle schema_version {}",
        declaration.schema_version
    );
    for name in [
        &declaration.items.enhance_gem,
        &declaration.items.refine_stone,
        &declaration.items.artifact_fragment,
        &declaration.items.high_artifact_fragment,
    ] {
        ensure!(
            items.definition(name).is_some(),
            "recycle item '{}' missing from item catalogue",
            name
        );
    }
    let mut seen = HashSet::new();
    for rule in &declaration.classes {
        ensure!(
            (1..=4).contains(&rule.item_class),
            "recycle item_class {} must be in 1..=4",
            rule.item_class
        );
        ensure!(
            seen.insert(rule.item_class),
            "duplicate recycle item_class {}",
            rule.item_class
        );
        for ppm in [
            rule.enhance_gem_ppm,
            rule.refine_stone_ppm,
            rule.inlay_gem_ppm,
            rule.artifact_fragment_ppm,
        ] {
            ensure!(ppm <= PPM_SCALE, "recycle ppm {ppm} exceeds {PPM_SCALE}");
        }
    }
    ensure!(seen.len() == 4, "recycle declaration must cover classes 1..=4");
    Ok(RecycleRules {
        daily_caps: declaration.daily_caps,
        items: declaration.items,
        classes: declaration.classes,
    })
}
