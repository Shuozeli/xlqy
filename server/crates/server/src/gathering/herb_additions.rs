//! Versioned additions to the source gathering tables
//! (docs/potion-scaling-design.md §4, orphan herbs).
//!
//! `data/gathering/catalogue.json` stays a faithful projection of the selected
//! `GetItem.txt`/`DigItem.txt`. `data/gathering/herb_additions.json` adds the
//! herbs the repaired top recipes consume, inserted right after the table's
//! `等级` row so the ordered source walk tries them early; a successful key
//! still rotates to the tail. Validation fails closed.
use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;

use super::{ResourceEntry, SourceCategory};
use crate::items::ItemCatalogue;

pub(super) const PATH: &str = "gathering/herb_additions.json";
const FORMAT: &str = "xlqy-gathering-additions";
const SCHEMA_VERSION: u32 = 1;
/// `m_GetItem` (herb gathering) source action.
const GATHER_ACTION: u8 = 5;
/// Source material kind; gathering rewards are materials or later kinds.
const FIRST_REWARD_KIND: u8 = 10;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Declaration {
    format: String,
    schema_version: u32,
    #[allow(dead_code)] // provenance for audits; never interpreted
    provenance: HashMap<String, String>,
    additions: Vec<AdditionDecl>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AdditionDecl {
    table: String,
    item: String,
    value: u16,
}

pub(super) fn load(
    data_dir: &Path,
    categories: &mut [SourceCategory],
    items: &ItemCatalogue,
) -> Result<usize> {
    let path = data_dir.join(PATH);
    let raw = std::fs::read_to_string(&path)
        .with_context(|| format!("read gathering additions {}", path.display()))?;
    apply(&raw, categories, items)
        .with_context(|| format!("validate gathering additions {}", path.display()))
}

pub(super) fn apply(
    raw: &str,
    categories: &mut [SourceCategory],
    items: &ItemCatalogue,
) -> Result<usize> {
    let declaration: Declaration = serde_json::from_str(raw)?;
    ensure!(
        declaration.format == FORMAT && declaration.schema_version == SCHEMA_VERSION,
        "unsupported gathering addition declaration {} v{}",
        declaration.format,
        declaration.schema_version
    );
    let Some(gather) = categories
        .iter_mut()
        .find(|category| category.source_action == GATHER_ACTION)
    else {
        bail!("the herb gathering category is missing");
    };
    let mut inserted: HashMap<String, usize> = HashMap::new();
    let mut seen = HashSet::new();
    for addition in &declaration.additions {
        ensure!(
            seen.insert((addition.table.as_str(), addition.item.as_str())),
            "gathering addition {}/{} is declared twice",
            addition.table,
            addition.item
        );
        ensure!(
            (1..=10_000).contains(&addition.value),
            "gathering addition {}/{} value {} is outside 1..=10000",
            addition.table,
            addition.item,
            addition.value
        );
        let Some(definition) = items.definition(&addition.item) else {
            bail!(
                "gathering addition item {} is not in the item catalogue",
                addition.item
            );
        };
        ensure!(
            definition.kind.source_id >= FIRST_REWARD_KIND,
            "gathering addition {} is not a source material/object item",
            addition.item
        );
        let Some(table) = gather
            .tables
            .iter_mut()
            .find(|table| table.name == addition.table)
        else {
            bail!(
                "gathering addition names unknown herb table {}",
                addition.table
            );
        };
        ensure!(
            table
                .entries
                .iter()
                .all(|entry| entry.name != addition.item),
            "{} already yields {}",
            addition.table,
            addition.item
        );
        let Some(level_row) = table.entries.iter().position(|entry| entry.is_level) else {
            bail!(
                "herb table {} has no 等级 row to insert after",
                addition.table
            );
        };
        let offset = inserted.entry(addition.table.clone()).or_default();
        table.entries.insert(
            level_row + 1 + *offset,
            ResourceEntry {
                name: addition.item.clone(),
                value: addition.value,
                is_level: false,
                // Not a source row; the source files are unchanged.
                source_line: 0,
            },
        );
        *offset += 1;
    }
    Ok(declaration.additions.len())
}

#[cfg(test)]
#[path = "herb_additions_tests.rs"]
mod tests;
