//! Level-scaled restore floor for kind-11 potions (docs/potion-scaling-design.md).
//!
//! The source restores a flat `m_Life/m_Thew/m_Mana`. This remake keeps that
//! value as a floor and lifts it to `floor(pool_max × pct_bp / 10000)` when the
//! character's current maximum is large enough:
//!
//! ```text
//! heal = max(flat, floor(pool_max × pct_bp / 10000))
//! ```
//!
//! The per-item percentages live in the versioned declaration
//! `data/items/potion_scaling.json`. It is validated fail-closed against the
//! item catalogue at startup, converted into a typed table and never served:
//! clients receive the percentages inside the FlatBuffers item catalogue.
use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;

use crate::items::{ItemCatalogue, ItemDefinition};

#[cfg(test)]
pub(crate) const PATH: &str = "items/potion_scaling.json";
const FORMAT: &str = "xlqy-potion-scaling";
const SCHEMA_VERSION: u32 = 1;
/// Food items (`ITEM_FOOD`).
const FOOD_KIND: u8 = 11;
/// Upper bound for any declared percentage: 20% of the pool.
pub const MAX_PCT_BP: u16 = 2_000;
const BASIS_POINTS: i64 = 10_000;

/// Restored resources in the `food_total` / `food_per_second` slot order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Resource {
    Life,
    Thew,
    Mana,
}

impl Resource {
    pub const ALL: [Self; 3] = [Self::Life, Self::Thew, Self::Mana];

    pub fn index(self) -> usize {
        match self {
            Self::Life => 0,
            Self::Thew => 1,
            Self::Mana => 2,
        }
    }

    /// The source flat amount of `definition` for this resource.
    pub fn flat(self, definition: &ItemDefinition) -> i32 {
        match self {
            Self::Life => definition.stats.life,
            Self::Thew => definition.stats.thew,
            Self::Mana => definition.stats.mana,
        }
    }
}

/// `max(flat, floor(pool_max × pct_bp / 10000))`. A resource the item does
/// not restore (`flat <= 0`) or a zero percentage keeps the source value.
pub fn scaled_amount(flat: i32, pool_max: i32, pct_bp: u16) -> i32 {
    if flat <= 0 || pct_bp == 0 {
        return flat;
    }
    let scaled = i64::from(pool_max.max(0)) * i64::from(pct_bp) / BASIS_POINTS;
    flat.max(i32::try_from(scaled).unwrap_or(i32::MAX))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Declaration {
    pub(crate) format: String,
    pub(crate) schema_version: u32,
    #[allow(dead_code)] // provenance for audits; never interpreted
    pub(crate) provenance: HashMap<String, String>,
    pub(crate) rounding: String,
    pub(crate) pool: String,
    pub(crate) ladder: LadderDecl,
    pub(crate) items: Vec<ItemDecl>,
    pub(crate) unscaled: Vec<UnscaledDecl>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LadderDecl {
    pub(crate) base_bp: u16,
    pub(crate) step_bp: u16,
    pub(crate) max_tier: u8,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ItemDecl {
    pub(crate) item_id: String,
    pub(crate) item_name: String,
    pub(crate) resource: Resource,
    pub(crate) flat: i32,
    pub(crate) duration_seconds: i32,
    pub(crate) tier: u8,
    pub(crate) pct_bp: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UnscaledDecl {
    pub(crate) item_id: String,
    pub(crate) item_name: String,
    #[allow(dead_code)] // documentation only
    pub(crate) reason: String,
}

/// Typed, validated percentage table keyed by item id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PotionScaling {
    by_item: HashMap<String, [u16; 3]>,
}

impl PotionScaling {
    pub fn load(data_root: &Path, items: &ItemCatalogue) -> Result<Self> {
        let path = data_root.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read potion scaling {}", path.display()))?;
        let declaration = crate::world_tables_fbs::items_shops::decode_potion_scaling(&raw)
            .with_context(|| format!("decode potion scaling {}", path.display()))?;
        Self::from_decl(declaration, items)
            .with_context(|| format!("validate potion scaling {}", path.display()))
    }

    fn from_decl(declaration: Declaration, items: &ItemCatalogue) -> Result<Self> {
        ensure!(
            declaration.format == FORMAT && declaration.schema_version == SCHEMA_VERSION,
            "unsupported potion scaling declaration {} v{}",
            declaration.format,
            declaration.schema_version
        );
        ensure!(
            declaration.rounding == "floor",
            "unsupported potion scaling rounding '{}'",
            declaration.rounding
        );
        ensure!(
            declaration.pool == "current_max_at_use",
            "unsupported potion scaling pool '{}'",
            declaration.pool
        );
        let ladder = &declaration.ladder;
        ensure!(
            u32::from(ladder.base_bp) + u32::from(ladder.step_bp) * u32::from(ladder.max_tier)
                <= u32::from(MAX_PCT_BP),
            "potion scaling ladder exceeds {MAX_PCT_BP} basis points"
        );

        let mut table = Self::default();
        for row in &declaration.items {
            let definition = restore_item(items, &row.item_id, &row.item_name)?;
            let flat = row.resource.flat(definition);
            ensure!(
                flat > 0,
                "potion scaling row {} {:?} has no flat restore",
                row.item_name,
                row.resource
            );
            ensure!(
                row.flat == flat && row.duration_seconds == definition.behavior.duration_seconds,
                "potion scaling row {} {:?} declares {}/{}s but the catalogue has {}/{}s",
                row.item_name,
                row.resource,
                row.flat,
                row.duration_seconds,
                flat,
                definition.behavior.duration_seconds
            );
            ensure!(
                row.pct_bp <= MAX_PCT_BP,
                "potion scaling row {} pct_bp {} is outside 0..={MAX_PCT_BP}",
                row.item_name,
                row.pct_bp
            );
            ensure!(
                row.tier <= ladder.max_tier
                    && u32::from(row.pct_bp)
                        == u32::from(ladder.base_bp)
                            + u32::from(ladder.step_bp) * u32::from(row.tier),
                "potion scaling row {} tier {} does not match the ladder ({} bp)",
                row.item_name,
                row.tier,
                row.pct_bp
            );
            let entry = table.by_item.entry(row.item_id.clone()).or_insert([0; 3]);
            let slot = &mut entry[row.resource.index()];
            ensure!(
                *slot == 0,
                "duplicate potion scaling row {} {:?}",
                row.item_name,
                row.resource
            );
            *slot = row.pct_bp;
        }

        let mut unscaled = HashSet::new();
        for row in &declaration.unscaled {
            restore_item(items, &row.item_id, &row.item_name)?;
            ensure!(
                !table.by_item.contains_key(&row.item_id) && unscaled.insert(row.item_id.clone()),
                "potion {} is declared twice",
                row.item_name
            );
        }

        // Every source restore food is either scaled or explicitly flat.
        for definition in items.definitions() {
            if definition.kind.source_id != FOOD_KIND || !restores(definition) {
                continue;
            }
            let Some(pct) = table.by_item.get(&definition.id) else {
                ensure!(
                    unscaled.contains(&definition.id),
                    "restore food {} is missing from the potion scaling declaration",
                    definition.name
                );
                continue;
            };
            for resource in Resource::ALL {
                ensure!(
                    (resource.flat(definition) > 0) == (pct[resource.index()] > 0),
                    "potion {} must scale exactly the resources it restores",
                    definition.name
                );
            }
        }
        Ok(table)
    }

    /// Declared basis points per resource (`[life, thew, mana]`).
    pub fn pct_bp(&self, item_id: &str) -> [u16; 3] {
        self.by_item.get(item_id).copied().unwrap_or([0; 3])
    }

    /// The restore amounts (`[life, thew, mana]`) for `definition` given the
    /// user's current maxima at use time.
    pub fn amounts(&self, definition: &ItemDefinition, maxima: [i32; 3]) -> [i32; 3] {
        let pct = self.pct_bp(&definition.id);
        Resource::ALL.map(|resource| {
            let index = resource.index();
            scaled_amount(resource.flat(definition), maxima[index], pct[index])
        })
    }

    pub fn len(&self) -> usize {
        self.by_item.len()
    }
}

fn restores(definition: &ItemDefinition) -> bool {
    Resource::ALL
        .into_iter()
        .any(|resource| resource.flat(definition) > 0)
}

fn restore_item<'a>(items: &'a ItemCatalogue, id: &str, name: &str) -> Result<&'a ItemDefinition> {
    let Some(definition) = items.definition_by_id(id) else {
        bail!("potion scaling names unknown item {id} ({name})");
    };
    ensure!(
        definition.name == name,
        "potion scaling item {id} is {} in the catalogue, not {name}",
        definition.name
    );
    ensure!(
        definition.kind.source_id == FOOD_KIND,
        "potion scaling item {name} is not a kind-11 food"
    );
    ensure!(
        restores(definition),
        "potion scaling item {name} restores nothing"
    );
    Ok(definition)
}

#[cfg(test)]
impl PotionScaling {
    pub(crate) fn from_declaration(raw: &str, items: &ItemCatalogue) -> Result<Self> {
        let declaration: Declaration = serde_json::from_str(raw)?;
        Self::from_decl(declaration, items)
    }
}

#[cfg(test)]
#[path = "potion_scaling_tests.rs"]
mod tests;
