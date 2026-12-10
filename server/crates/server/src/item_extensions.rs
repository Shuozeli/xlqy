//! Remake-only items layered onto the source item catalogue
//! (`data/items/extension_items.json`, equipment progression v2).
//!
//! The source `ItemList.txt` catalogue (`catalogue.fbs`) is compiled offline
//! and pinned to the original files. Items the remake adds (first: 洗练石,
//! design §9.5) are declared here instead: each copies a source item's kind,
//! art, stacking and trade rules, and only changes its name, identity,
//! description and price; it never inherits the base item's use script. The declaration is validated fail-closed at
//! startup and converted into ordinary [`ItemDefinition`]s appended after the
//! source items; clients receive them inside the FlatBuffers item catalogue
//! like every other item. It is never served as JSON.
use std::collections::HashSet;
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;

use crate::items::ItemDefinition;

pub(crate) const PATH: &str = "items/extension_items.json";
const FORMAT: &str = "xlqy-extension-items";
const SCHEMA_VERSION: u32 = 1;
/// Identity prefix of every remake-only item.
pub(crate) const ID_PREFIX: &str = "item/extension/";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Declaration {
    format: String,
    schema_version: u32,
    #[allow(dead_code)] // provenance for reviewers
    provenance: String,
    items: Vec<DeclaredItem>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeclaredItem {
    name: String,
    id: String,
    /// Source item whose kind, art, stacking and rules are copied.
    base: String,
    description: String,
    /// `ItemList.txt` 价格 equivalent; 0 = no shop value.
    base_price: i32,
    /// Ordinary shops may buy it from players (`出售`).
    general_shop_can_sell: bool,
}

/// Build the declared items against the loaded source definitions.
pub(crate) fn load(data_root: &Path, source: &[ItemDefinition]) -> Result<Vec<ItemDefinition>> {
    let path = data_root.join(PATH);
    let raw =
        std::fs::read(&path).with_context(|| format!("read extension items {}", path.display()))?;
    let declaration: Declaration = serde_json::from_slice(&raw)
        .with_context(|| format!("parse extension items {}", path.display()))?;
    build(declaration, source)
}

fn build(declaration: Declaration, source: &[ItemDefinition]) -> Result<Vec<ItemDefinition>> {
    ensure!(
        declaration.format == FORMAT,
        "extension items declare format '{}', expected '{FORMAT}'",
        declaration.format
    );
    ensure!(
        declaration.schema_version == SCHEMA_VERSION,
        "unsupported extension item schema version {}",
        declaration.schema_version
    );
    let mut names = source
        .iter()
        .map(|item| item.name.as_str())
        .collect::<HashSet<_>>();
    let mut ids = source
        .iter()
        .map(|item| item.id.as_str())
        .collect::<HashSet<_>>();
    let mut built = Vec::with_capacity(declaration.items.len());
    for (offset, declared) in declaration.items.iter().enumerate() {
        let name = declared.name.trim();
        ensure!(
            !name.is_empty() && name == declared.name,
            "extension item has an empty or padded name"
        );
        ensure!(
            declared.id == format!("{ID_PREFIX}{name}"),
            "extension item '{name}' must use id {ID_PREFIX}{name}"
        );
        ensure!(
            names.insert(name),
            "extension item '{name}' duplicates an item"
        );
        ensure!(
            ids.insert(&declared.id),
            "extension item id {} is taken",
            declared.id
        );
        ensure!(
            !declared.description.trim().is_empty(),
            "extension item '{name}' needs a description"
        );
        ensure!(
            declared.base_price >= 0,
            "extension item '{name}' has a negative price"
        );
        let Some(base) = source.iter().find(|item| item.name == declared.base) else {
            bail!(
                "extension item '{name}' copies unknown item '{}'",
                declared.base
            );
        };
        ensure!(
            !base.kind.equipment && base.behavior.stack.enabled,
            "extension item '{name}' must copy a stackable non-equipment item"
        );
        let mut item = base.clone();
        item.id = declared.id.clone();
        item.name = name.to_string();
        item.source_order = source.len() + offset;
        item.description = declared.description.clone();
        item.economy.base_price = declared.base_price;
        item.economy.general_shop_can_sell = declared.general_shop_can_sell;
        // The base item's raw fields, with this item's own price and text.
        item.source_fields
            .insert("价格".into(), declared.base_price.to_string());
        item.source_fields
            .insert("简介".into(), declared.description.clone());
        // A material: the base item's use script (if any) is not copied.
        item.behavior.script_file = None;
        item.behavior.client_use_mode = None;
        built.push(item);
    }
    Ok(built)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 洗练 material (design §9.5): only earned in game, never sold.
    const REFINE_STONE: &str = "洗练石";

    fn declaration(items: &str) -> Declaration {
        serde_json::from_str(&format!(
            r#"{{"format":"xlqy-extension-items","schema_version":1,"provenance":"t","items":{items}}}"#
        ))
        .unwrap()
    }

    fn source() -> Vec<ItemDefinition> {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let items = crate::items::ItemCatalogue::load(&data).expect("items");
        items.definitions().cloned().collect()
    }

    #[test]
    fn refine_stone_is_a_stackable_copy_of_its_base_with_its_own_identity() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");

        // Act
        let items = crate::items::ItemCatalogue::load(&data).expect("items");

        // Assert
        let stone = items.definition(REFINE_STONE).expect("洗练石");
        assert_eq!(stone.id, format!("{ID_PREFIX}{REFINE_STONE}"));
        assert!(stone.behavior.stack.enabled);
        assert!(stone.behavior.script_file.is_none());
        assert_eq!(
            items.definition_by_id(&stone.id).unwrap().name,
            REFINE_STONE
        );
        assert!(items.new_slot(REFINE_STONE, 100).is_ok());
    }

    #[test]
    fn an_unknown_format_version_fails_closed() {
        // Arrange
        let mut declared = declaration("[]");
        declared.schema_version = 2;

        // Act
        let result = build(declared, &source());

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn a_name_that_shadows_a_source_item_fails_closed() {
        // Arrange
        let declared = declaration(
            r#"[{"name":"强化宝石","id":"item/extension/强化宝石","base":"强化宝石","description":"x","base_price":0,"general_shop_can_sell":false}]"#,
        );

        // Act
        let result = build(declared, &source());

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn an_unknown_field_fails_closed() {
        // Arrange
        let raw = r#"{"format":"xlqy-extension-items","schema_version":1,"provenance":"t","items":[],"extra":1}"#;

        // Act
        let result = serde_json::from_str::<Declaration>(raw);

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn copying_an_equipment_base_fails_closed() {
        // Arrange
        let declared = declaration(
            r#"[{"name":"新刀","id":"item/extension/新刀","base":"霜冥刃","description":"x","base_price":0,"general_shop_can_sell":false}]"#,
        );

        // Act
        let result = build(declared, &source());

        // Assert
        assert!(result.is_err());
    }
}
