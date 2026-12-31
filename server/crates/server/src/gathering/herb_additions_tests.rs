#![cfg(test)]
use super::super::SourceGatheringCatalogue;
use super::*;
use rand::{rngs::StdRng, SeedableRng};
use std::path::PathBuf;
use std::sync::OnceLock;
use xlqy3_shared::models::EntityInteraction;

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn items() -> &'static ItemCatalogue {
    static ITEMS: OnceLock<ItemCatalogue> = OnceLock::new();
    ITEMS.get_or_init(|| ItemCatalogue::load(&data_dir()).expect("source items"))
}

fn source_categories() -> Vec<SourceCategory> {
    let raw = std::fs::read(data_dir().join("gathering/catalogue.json")).expect("read gathering");
    let source: super::super::SourceFile = serde_json::from_slice(&raw).expect("parse gathering");
    source.categories
}

fn declaration() -> serde_json::Value {
    let raw = std::fs::read_to_string(data_dir().join(PATH)).expect("read additions");
    serde_json::from_str(&raw).expect("parse additions")
}

fn rejects(declaration: serde_json::Value) -> String {
    let mut categories = source_categories();
    let error = apply(&declaration.to_string(), &mut categories, items())
        .expect_err("declaration must be rejected");
    format!("{error:#}")
}

fn gathered(table: &str, attempts: usize) -> HashSet<String> {
    taken(EntityInteraction::Gather, table, attempts)
}

fn taken(action: EntityInteraction, table: &str, attempts: usize) -> HashSet<String> {
    let mut catalogue = SourceGatheringCatalogue::load(&data_dir(), items()).expect("gathering");
    let mut rng = StdRng::seed_from_u64(42);
    (0..attempts)
        .filter_map(|_| catalogue.roll(action, table, &mut rng))
        .map(|reward| reward.item_name)
        .collect()
}

#[test]
fn level_six_herb_nodes_yield_the_orphan_herbs() {
    // Arrange
    let orphans = ["鹿茸", "牛黄", "黄芩", "三界水"];
    // Act
    let rewards = gathered("六级药草", 400);
    // Assert
    for herb in orphans {
        assert!(rewards.contains(herb), "{herb} not gathered: {rewards:?}");
    }
    assert!(rewards.contains("乌蔹莓") && rewards.contains("芍药"));
}

#[test]
fn level_seven_herb_nodes_yield_the_orphan_herbs() {
    // Arrange
    let orphans = ["冬虫夏草", "蒴翟叶", "王不留行", "犀角"];
    // Act
    let rewards = gathered("七级药草", 400);
    // Assert
    for herb in orphans {
        assert!(rewards.contains(herb), "{herb} not gathered: {rewards:?}");
    }
    assert!(rewards.contains("何首乌"));
}

#[test]
fn a_vein_yields_the_ore_it_is_named_after_and_its_old_ores() {
    for (vein, old) in [("一级矿藏", "锡矿石"), ("三级灵石", "盐石")] {
        // Act
        let rewards = taken(EntityInteraction::Dig, vein, 400);
        // Assert
        assert!(rewards.contains(vein), "{vein}: {rewards:?}");
        assert!(rewards.contains(old), "{vein}: {rewards:?}");
    }
}

#[test]
fn additions_follow_the_level_row_in_declared_order() {
    // Arrange
    let mut categories = source_categories();
    let raw = declaration().to_string();
    // Act
    let added = apply(&raw, &mut categories, items()).expect("apply additions");
    // Assert
    assert_eq!(added, 10);
    let gather = categories.iter().find(|c| c.source_action == 5).unwrap();
    let table = gather.tables.iter().find(|t| t.name == "六级药草").unwrap();
    let names: Vec<_> = table.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(&names[..5], ["等级", "鹿茸", "牛黄", "黄芩", "三界水"]);
}

#[test]
fn unknown_schema_version_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["schema_version"] = 2.into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("unsupported gathering addition"), "{error}");
}

#[test]
fn unknown_field_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["additions"][0]["level"] = 6.into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("unknown field"), "{error}");
}

#[test]
fn unknown_table_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["additions"][0]["table"] = "八级药草".into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("unknown table"), "{error}");
}

#[test]
fn unknown_item_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["additions"][0]["item"] = "鹿茸王".into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("not in the item catalogue"), "{error}");
}

#[test]
fn equipment_reward_is_rejected() {
    // Arrange
    let weapon = items()
        .definitions()
        .find(|definition| definition.kind.source_id < 10)
        .unwrap();
    let mut declaration = declaration();
    declaration["additions"][0]["item"] = weapon.name.clone().into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("not a source material"), "{error}");
}

#[test]
fn herb_already_in_the_table_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["additions"][4]["item"] = "何首乌".into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("already yields"), "{error}");
}

#[test]
fn zero_value_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["additions"][0]["value"] = 0.into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("outside 1..=10000"), "{error}");
}

#[test]
fn duplicate_addition_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    let first = declaration["additions"][0].clone();
    declaration["additions"].as_array_mut().unwrap().push(first);
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("declared twice"), "{error}");
}
