#![cfg(test)]
use super::*;
use std::path::PathBuf;
use std::sync::OnceLock;

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn items() -> &'static ItemCatalogue {
    static ITEMS: OnceLock<ItemCatalogue> = OnceLock::new();
    ITEMS.get_or_init(|| ItemCatalogue::load(&data_dir()).expect("source items"))
}

fn declaration() -> serde_json::Value {
    let raw = std::fs::read_to_string(data_dir().join(PATH)).expect("read declaration");
    serde_json::from_str(&raw).expect("parse declaration")
}

fn rejects(declaration: serde_json::Value) -> String {
    let error = PotionScaling::from_declaration(&declaration.to_string(), items())
        .expect_err("declaration must be rejected");
    format!("{error:#}")
}

fn row_index(declaration: &serde_json::Value, name: &str) -> usize {
    declaration["items"]
        .as_array()
        .unwrap()
        .iter()
        .position(|row| row["item_name"] == name)
        .unwrap_or_else(|| panic!("row {name}"))
}

fn definition(name: &str) -> &'static ItemDefinition {
    items()
        .definition(name)
        .unwrap_or_else(|| panic!("item {name}"))
}

const NO_POOL: [i32; 3] = [0; 3];

#[test]
fn flat_wins_below_the_breakpoint() {
    // Arrange: 金创药 60 life, 4% → breakpoint pool 1500.
    let potion = definition("金创药");
    // Act
    let amounts = items().restore_amounts(potion, [685, 656, 747]);
    // Assert
    assert_eq!(amounts, [60, 0, 0]);
}

#[test]
fn percentage_wins_above_the_breakpoint() {
    // Arrange
    let potion = definition("金创药");
    // Act
    let amounts = items().restore_amounts(potion, [8_616, 6_488, 7_717]);
    // Assert: floor(8616 × 400 / 10000) = 344.
    assert_eq!(amounts, [344, 0, 0]);
}

#[test]
fn formula_floors_at_several_pool_sizes() {
    // Arrange
    let cases = [
        (60, 0, 400, 60),
        (60, 1_499, 400, 60),
        (60, 1_500, 400, 60),
        (60, 1_525, 400, 61),
        (60, 9_460, 400, 378),
        (550, 9_460, 700, 662),
        (1_100, 9_460, 1_000, 1_100),
        (1_100, 11_001, 1_000, 1_100),
        (1_100, 11_010, 1_000, 1_101),
        (60, -5, 400, 60),
        (60, i32::MAX, MAX_PCT_BP, 429_496_729),
    ];
    for (flat, pool, pct, expected) in cases {
        // Act
        let amount = scaled_amount(flat, pool, pct);
        // Assert
        assert_eq!(amount, expected, "flat {flat} pool {pool} pct {pct}");
    }
}

#[test]
fn every_tier_follows_the_four_to_ten_percent_ladder() {
    // Arrange: one timed life food per tier (price 8 … 110) and its pct.
    let ladder = [
        ("金创药", 400),
        ("大补丹", 460),
        ("紫金散", 520),
        ("保济丸", 580),
        ("无常丹", 640),
        ("玉珍散", 700),
        ("镇心理气丹", 760),
        ("回阳正气丹", 820),
        ("天香玉露丸", 880),
        ("天王保命丹", 940),
        ("生生造化丹", 1_000),
    ];
    for (name, pct) in ladder {
        let potion = definition(name);
        // Act
        let declared = items().potion_scaling().pct_bp(&potion.id);
        let at_large_pool = items().restore_amounts(potion, [100_000, 0, 0]);
        // Assert
        assert_eq!(declared, [pct, 0, 0], "{name}");
        assert_eq!(at_large_pool[0], i32::from(pct) * 10, "{name}");
    }
}

#[test]
fn pills_are_tiered_by_their_ladder_amount() {
    // Arrange
    let pills = [("坤灵丹", 400), ("玉华丹", 700), ("七彩金丹", 1_000)];
    for (name, pct) in pills {
        // Act
        let declared = items().potion_scaling().pct_bp(&definition(name).id);
        // Assert
        assert_eq!(declared, [pct, 0, 0], "{name}");
    }
}

#[test]
fn mana_and_thew_items_scale_their_own_pool() {
    // Arrange: 二锅头 (mana 60) and 包子 (thew 60), both tier 0.
    let wine = definition("二锅头");
    let bun = definition("包子");
    let maxima = [9_460, 7_302, 8_653];
    // Act
    let wine_amounts = items().restore_amounts(wine, maxima);
    let bun_amounts = items().restore_amounts(bun, maxima);
    // Assert
    assert_eq!(wine_amounts, [0, 0, 346]);
    assert_eq!(bun_amounts, [0, 292, 0]);
}

#[test]
fn cash_and_event_items_stay_flat() {
    // Arrange
    let huge = [1_000_000; 3];
    for (name, flat) in [
        ("长白参王", [5_000, 0, 0]),
        ("九转金丹", [5_000, 5_000, 5_000]),
        ("喜糖", [50, 50, 50]),
        ("小止血散", [60, 0, 0]),
    ] {
        // Act
        let amounts = items().restore_amounts(definition(name), huge);
        // Assert
        assert_eq!(amounts, flat, "{name}");
    }
}

#[test]
fn zero_pct_keeps_the_flat_value() {
    // Arrange
    let potion = definition("金创药");
    let empty = PotionScaling::default();
    // Act
    let amounts = empty.amounts(potion, [100_000; 3]);
    // Assert
    assert_eq!(amounts, [60, 0, 0]);
}

#[test]
fn shipped_declaration_covers_every_restore_food() {
    // Arrange
    let restore_foods = items()
        .definitions()
        .filter(|d| d.kind.source_id == FOOD_KIND && restores(d))
        .count();
    // Act
    let scaled = items().potion_scaling().len();
    // Assert: 79 scaled + 13 explicitly flat cash/event foods.
    assert_eq!(scaled, 79);
    assert_eq!(restore_foods, 79 + 13);
    assert_eq!(
        items().restore_amounts(definition("老白干"), NO_POOL),
        [0; 3]
    );
}

#[test]
fn unknown_schema_version_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["schema_version"] = 2.into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(
        error.contains("unsupported potion scaling declaration"),
        "{error}"
    );
}

#[test]
fn unknown_field_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["items"][0]["cap"] = 5.into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("unknown field"), "{error}");
}

#[test]
fn unknown_rounding_and_pool_are_rejected() {
    // Arrange
    let mut rounding = declaration();
    rounding["rounding"] = "round".into();
    let mut pool = declaration();
    pool["pool"] = "base_max".into();
    // Act
    let rounding_error = rejects(rounding);
    let pool_error = rejects(pool);
    // Assert
    assert!(rounding_error.contains("rounding"), "{rounding_error}");
    assert!(pool_error.contains("pool"), "{pool_error}");
}

#[test]
fn unknown_item_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["items"][0]["item_id"] = "item/0000000000000000".into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("unknown item"), "{error}");
}

#[test]
fn mismatched_item_name_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["items"][0]["item_name"] = "金疮药".into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("in the catalogue"), "{error}");
}

#[test]
fn non_food_item_is_rejected() {
    // Arrange: 鹿茸 is a material, not a kind-11 restore food.
    let mut declaration = declaration();
    let herb = definition("鹿茸");
    declaration["unscaled"][0]["item_id"] = herb.id.clone().into();
    declaration["unscaled"][0]["item_name"] = herb.name.clone().into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("not a kind-11 food"), "{error}");
}

#[test]
fn food_that_restores_nothing_is_rejected() {
    // Arrange: 老白干 is kind 11 with zero life/thew/mana.
    let mut declaration = declaration();
    let wine = definition("老白干");
    declaration["unscaled"][0]["item_id"] = wine.id.clone().into();
    declaration["unscaled"][0]["item_name"] = wine.name.clone().into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("restores nothing"), "{error}");
}

#[test]
fn resource_without_a_flat_value_is_rejected() {
    // Arrange: 金创药 restores life only.
    let mut declaration = declaration();
    let index = row_index(&declaration, "金创药");
    declaration["items"][index]["resource"] = "mana".into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("no flat restore"), "{error}");
}

#[test]
fn stale_flat_value_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    let index = row_index(&declaration, "金创药");
    declaration["items"][index]["flat"] = 70.into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("declares 70/5s"), "{error}");
}

#[test]
fn pct_out_of_range_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["items"][0]["pct_bp"] = 2_001.into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("outside 0..=2000"), "{error}");
}

#[test]
fn pct_off_the_ladder_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["items"][0]["pct_bp"] = 450.into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("does not match the ladder"), "{error}");
}

#[test]
fn ladder_above_the_cap_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["ladder"]["step_bp"] = 200.into();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("ladder exceeds"), "{error}");
}

#[test]
fn duplicate_row_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    let first = declaration["items"][0].clone();
    declaration["items"].as_array_mut().unwrap().push(first);
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("duplicate potion scaling row"), "{error}");
}

#[test]
fn scaled_item_also_listed_as_flat_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    let row = declaration["items"][0].clone();
    declaration["unscaled"][0]["item_id"] = row["item_id"].clone();
    declaration["unscaled"][0]["item_name"] = row["item_name"].clone();
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("declared twice"), "{error}");
}

#[test]
fn missing_restore_food_is_rejected() {
    // Arrange
    let mut declaration = declaration();
    declaration["unscaled"].as_array_mut().unwrap().remove(0);
    // Act
    let error = rejects(declaration);
    // Assert
    assert!(error.contains("missing from the potion scaling"), "{error}");
}
