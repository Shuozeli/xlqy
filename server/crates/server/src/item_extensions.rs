//! Remake-only items layered onto the source item catalogue
//! (`data/items/extension_items.json`, equipment progression v2).
//!
//! The source `ItemList.txt` catalogue (`catalogue.fbs`) is compiled offline
//! and pinned to the original files. Items the remake adds (first: 洗练石,
//! design §9.5) are declared here instead: each copies a source item's kind,
//! art, stacking and trade rules, and only changes its name, identity,
//! description and price; it never inherits the base item's use script. An
//! optional `icon` names another source item whose existing art (`图像`,
//! visual asset) is shown instead of the base item's, so a material can look
//! different from the item it copies without new art (灵兽谷 gems, owner
//! request 2026-12-11). The declaration is validated fail-closed at
//! startup and converted into ordinary [`ItemDefinition`]s appended after the
//! source items; clients receive them inside the FlatBuffers item catalogue
//! like every other item. It is never served as JSON.
use std::collections::HashSet;
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;

use crate::items::ItemDefinition;

#[cfg(test)]
pub(crate) const PATH: &str = "items/extension_items.json";
const FORMAT: &str = "xlqy-extension-items";
const SCHEMA_VERSION: u32 = 1;
/// Identity prefix of every remake-only item.
pub(crate) const ID_PREFIX: &str = "item/extension/";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Declaration {
    pub(crate) format: String,
    pub(crate) schema_version: u32,
    #[allow(dead_code)] // provenance for reviewers
    pub(crate) provenance: String,
    pub(crate) items: Vec<DeclaredItem>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeclaredItem {
    pub(crate) name: String,
    pub(crate) id: String,
    /// Source item whose kind, art, stacking and rules are copied.
    pub(crate) base: String,
    pub(crate) description: String,
    /// `ItemList.txt` 价格 equivalent; 0 = no shop value.
    pub(crate) base_price: i32,
    /// Ordinary shops may buy it from players (`出售`).
    pub(crate) general_shop_can_sell: bool,
    /// Optional custom XLQY 3.0 icon relative to `assets/` (must be `items/v3/<slug>.png`).
    #[serde(default)]
    pub(crate) visual_asset_id: Option<String>,
    /// Source item whose existing icon is shown instead of the base item's.
    /// Absent: the base item's icon.
    #[serde(default)]
    pub(crate) icon: Option<String>,
}

fn is_valid_v3_visual_id(id: &str) -> bool {
    let Some(file) = id.strip_prefix("items/v3/") else {
        return false;
    };
    !file.is_empty()
        && file.ends_with(".png")
        && !file.contains('/')
        && !file.contains("..")
        && file.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.')
        })
}

/// Build the declared items against the loaded source definitions.
pub(crate) fn load(data_root: &Path, source: &[ItemDefinition]) -> Result<Vec<ItemDefinition>> {
    let path = data_root.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
    let raw = std::fs::read(&path)
        .with_context(|| format!("read extension items {}", path.display()))?;
    let declaration = crate::world_tables_fbs::items_shops::decode_extension_items(&raw)
        .with_context(|| format!("decode extension items {}", path.display()))?;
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
        ensure!(names.insert(name), "extension item '{name}' duplicates an item");
        ensure!(ids.insert(&declared.id), "extension item id {} is taken", declared.id);
        ensure!(
            !declared.description.trim().is_empty(),
            "extension item '{name}' needs a description"
        );
        ensure!(
            declared.base_price >= 0,
            "extension item '{name}' has a negative price"
        );
        let Some(base) = source.iter().find(|item| item.name == declared.base) else {
            bail!("extension item '{name}' copies unknown item '{}'", declared.base);
        };
        ensure!(
            !base.kind.equipment && base.behavior.stack.enabled,
            "extension item '{name}' must copy a stackable non-equipment item"
        );
        let mut item = base.clone();
        if let Some(icon) = &declared.icon {
            let Some(art) = source.iter().find(|item| &item.name == icon) else {
                bail!("extension item '{name}' takes its icon from unknown item '{icon}'");
            };
            ensure!(
                art.visual_asset_id != base.visual_asset_id,
                "extension item '{name}' icon '{icon}' is the base item's icon"
            );
            item.visual_asset_id = art.visual_asset_id.clone();
            item.image_base = art.image_base.clone();
            item.source_fields
                .insert("图像".into(), art.image_base.clone());
        }
        item.id = declared.id.clone();
        item.name = name.to_string();
        item.source_order = source.len() + offset;
        item.description = declared.description.clone();
        item.economy.base_price = declared.base_price;
        item.economy.general_shop_can_sell = declared.general_shop_can_sell;
        if let Some(visual_id) = declared.visual_asset_id.as_deref() {
            ensure!(
                is_valid_v3_visual_id(visual_id),
                "extension item '{name}' declares invalid visual_asset_id '{visual_id}'"
            );
            item.visual_asset_id = visual_id.to_owned();
        }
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
        assert_eq!(items.definition_by_id(&stone.id).unwrap().name, REFINE_STONE);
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

    #[test]
    fn custom_v3_icons_load_for_remake_items_and_reject_unsafe_paths() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let items = crate::items::ItemCatalogue::load(&data).expect("items");
        for (name, expected) in [
            ("秘境卷轴", "items/v3/secret_realm_scroll.png"),
            ("免死丹", "items/v3/death_immunity_pill.png"),
            ("升级宝石", "items/v3/upgrade_gem.png"),
            ("单宠灵泉露", "items/v3/pet_spring_dew.png"),
            ("妖骨", "items/v3/demon_bone.png"),
            ("一级矿藏", "items/v3/iron_ore_t1.png"),
            ("钱袋(5万)", "items/v3/money_pouch_50k.png"),
            ("生命宝石", "items/v3/gem_hp.png"),
            ("冰攻宝石", "items/v3/gem_ice_atk.png"),
        ] {
            let def = items.definition(name).expect(name);
            assert_eq!(def.visual_asset_id, expected, "{name}");
            assert!(def.behavior.stack.enabled, "{name} should stack");
        }
        for tradable in ["升级宝石", "单宠灵泉露", "兽魂石", "坐骑灵羽", "妖骨", "一级矿藏", "生命宝石"] {
            let def = items.definition(tradable).expect(tradable);
            assert!(def.behavior.can_trade, "{tradable} must be tradable on stalls");
        }

        let bad = declaration(
            r#"[{"name":"坏物品","id":"item/extension/坏物品","base":"强化宝石","description":"x","base_price":0,"general_shop_can_sell":false,"visual_asset_id":"../escape.png"}]"#,
        );
        assert!(build(bad, &source()).is_err());
    }

    /// The pictures are not in the repository, and a missing one only shows
    /// as an empty cell in the game. The release check runs this against the
    /// package it is about to ship.
    #[test]
    fn every_custom_icon_is_a_picture_in_the_asset_package() {
        // Arrange
        let Some(assets) = crate::map_transport::test_assets::optional_assets() else {
            return;
        };
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let raw = std::fs::read(data.join(PATH)).expect("declaration");
        let declared: Declaration = serde_json::from_slice(&raw).expect("declaration");

        // Act
        let missing: Vec<String> = declared
            .items
            .into_iter()
            .filter_map(|item| item.visual_asset_id)
            .filter(|icon| {
                let picture = std::fs::read(assets.join(icon)).unwrap_or_default();
                !picture.starts_with(b"\x89PNG\r\n\x1a\n")
            })
            .collect();

        // Assert
        assert!(missing.is_empty(), "no picture for {missing:?}");
    }

    #[test]
    fn beast_valley_gems_show_their_own_icons_not_the_enhancement_gem() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");

        // Act
        let items = crate::items::ItemCatalogue::load(&data).expect("items");

        // Assert
        let visual = |name: &str| items.definition(name).unwrap().visual_asset_id.clone();
        let gem = visual("强化宝石");
        assert_eq!(visual("兽魂石"), visual("定海神珠"), "兽魂石 uses the 定海神珠 art");
        assert_eq!(visual("灵泉露"), visual("玛瑙结晶"), "灵泉露 uses the 玛瑙结晶 art");
        assert_ne!(visual("兽魂石"), gem);
        assert_ne!(visual("灵泉露"), gem);
        assert_ne!(visual("兽魂石"), visual("灵泉露"));
        for (name, art) in [("兽魂石", "定海神珠"), ("灵泉露", "玛瑙结晶")] {
            let item = items.definition(name).unwrap();
            let source = items.definition(art).unwrap();
            assert_eq!(item.image_base, source.image_base);
            assert_eq!(item.source_fields.get("图像"), Some(&source.image_base));
            // Only the art item itself and this gem show the icon.
            let sharing: Vec<_> = items
                .definitions()
                .filter(|other| other.visual_asset_id == item.visual_asset_id)
                .map(|other| other.name.as_str())
                .collect();
            assert_eq!(sharing, [art, name], "{name}");
            // Kind, stacking and rules still come from 强化宝石.
            assert_eq!(item.kind.source_id, items.definition("强化宝石").unwrap().kind.source_id);
            assert!(item.behavior.stack.enabled);
        }
    }

    #[test]
    fn an_icon_from_an_unknown_item_fails_closed() {
        // Arrange
        let declared = declaration(
            r#"[{"name":"新石","id":"item/extension/新石","base":"强化宝石","description":"x","base_price":0,"general_shop_can_sell":false,"icon":"没有这件"}]"#,
        );

        // Act
        let result = build(declared, &source());

        // Assert
        assert!(result.is_err());
    }

    #[test]
    fn an_icon_equal_to_the_base_icon_fails_closed() {
        // Arrange
        let declared = declaration(
            r#"[{"name":"新石","id":"item/extension/新石","base":"强化宝石","description":"x","base_price":0,"general_shop_can_sell":false,"icon":"堇青石"}]"#,
        );

        // Act
        let result = build(declared, &source());

        // Assert
        assert!(result.is_err());
    }
}
