//! Fail-closed loading of `data/items/equipment_lines.json` and the data lint.
#![cfg(test)]
use super::catalogue::{EquipmentLineCatalogue, MAX_TARGET_TIER};
use super::declaration::PATH;
use crate::items::ItemCatalogue;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

pub(super) fn items() -> &'static ItemCatalogue {
    static ITEMS: OnceLock<ItemCatalogue> = OnceLock::new();
    ITEMS.get_or_init(|| ItemCatalogue::load(&data_dir()).expect("item catalogue"))
}

fn production_json() -> Value {
    let raw = std::fs::read_to_string(data_dir().join(PATH)).expect("declaration");
    serde_json::from_str(&raw).expect("json")
}

fn load(value: &Value) -> anyhow::Result<EquipmentLineCatalogue> {
    EquipmentLineCatalogue::from_declaration(&value.to_string(), items())
}

fn line_mut<'a>(value: &'a mut Value, id: &str) -> &'a mut Value {
    value["lines"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|line| line["id"] == id)
        .expect("line")
}

fn rejection(mutate: impl FnOnce(&mut Value)) -> String {
    let mut value = production_json();
    mutate(&mut value);
    format!(
        "{:#}",
        load(&value).expect_err("declaration must be rejected")
    )
}

#[test]
fn production_declaration_loads_every_line() {
    // Arrange
    let value = production_json();

    // Act
    let catalogue = load(&value).expect("production declaration");

    // Assert
    assert_eq!(catalogue.len(), 55);
    assert_eq!(
        catalogue
            .lines()
            .iter()
            .filter(|line| line.upgradable)
            .count(),
        34
    );
}

#[test]
fn a_line_addresses_its_template_by_tier() {
    // Arrange
    let catalogue = load(&production_json()).unwrap();
    let blade = items().definition("闪电刀").expect("50级释家男刀");

    // Act
    let member = catalogue
        .line("weapon/释/男/main")
        .and_then(|line| line.tier(50));

    // Assert
    assert_eq!(member.map(|member| member.name.as_str()), Some("闪电刀"));
    assert_eq!(
        catalogue.line_of(&blade.id).map(|line| line.id.as_str()),
        Some("weapon/释/男/main")
    );
    assert_eq!(catalogue.tier_of(&blade.id), Some(50));
}

#[test]
fn upgrades_stop_at_the_ninety_band() {
    // Arrange
    let catalogue = load(&production_json()).unwrap();
    let line = catalogue.line("weapon/释/男/main").unwrap();

    // Act
    let from_eighty = line.successor(80).map(|member| member.tier);
    let from_ninety = line.successor(90);

    // Assert
    assert_eq!(from_eighty, Some(MAX_TARGET_TIER));
    assert!(from_ninety.is_none());
    assert!(
        line.tier(100).is_some(),
        "the 100 template stays in the line"
    );
}

#[test]
fn excluded_items_are_non_upgradable_lines() {
    // Arrange
    let catalogue = load(&production_json()).unwrap();

    // Act
    let tian = catalogue.line("weapon/释/男/天霜冥刃").unwrap();
    let junzi = catalogue.line("ring/通用/男/君子钻戒").unwrap();

    // Assert
    assert_eq!(tian.members.len(), 1);
    assert_eq!(junzi.members.len(), 6);
    assert!(tian.successor(60).is_none());
    assert!(junzi.successor(20).is_none());
}

#[test]
fn unknown_schema_version_is_rejected() {
    // Arrange / Act
    let error = rejection(|value| value["schema_version"] = 2.into());

    // Assert
    assert!(error.contains("unsupported"), "{error}");
}

#[test]
fn unknown_field_is_rejected() {
    // Arrange / Act
    let error = rejection(|value| value["lines"][0]["bonus"] = 1.into());

    // Assert
    assert!(error.contains("unknown field"), "{error}");
}

#[test]
fn unknown_item_is_rejected() {
    // Arrange / Act
    let error = rejection(|value| value["lines"][0]["members"][0]["item"] = "item/0000".into());

    // Assert
    assert!(error.contains("unknown item"), "{error}");
}

#[test]
fn slot_mismatch_is_rejected() {
    // Arrange / Act
    let error = rejection(|value| {
        let line = line_mut(value, "weapon/释/男/天霜冥刃");
        line["slot"] = "hat".into();
        line["id"] = "hat/释/男/天霜冥刃".into();
    });

    // Assert
    assert!(error.contains("slot/profession/gender"), "{error}");
}

#[test]
fn profession_mismatch_is_rejected() {
    // Arrange / Act
    let error = rejection(|value| {
        let line = line_mut(value, "weapon/释/男/天霜冥刃");
        line["profession"] = 3.into();
        line["id"] = "weapon/道/男/天霜冥刃".into();
    });

    // Assert
    assert!(error.contains("slot/profession/gender"), "{error}");
}

#[test]
fn gender_mismatch_is_rejected() {
    // Arrange / Act
    let error = rejection(|value| {
        let line = line_mut(value, "weapon/释/男/天霜冥刃");
        line["gender"] = 2.into();
        line["id"] = "weapon/释/女/天霜冥刃".into();
    });

    // Assert
    assert!(error.contains("slot/profession/gender"), "{error}");
}

#[test]
fn id_that_disagrees_with_the_line_is_rejected() {
    // Arrange / Act
    let error =
        rejection(|value| line_mut(value, "weapon/释/男/main")["id"] = "weapon/道/男/main".into());

    // Assert
    assert!(error.contains("does not start with"), "{error}");
}

#[test]
fn non_consecutive_tiers_are_rejected() {
    // Arrange / Act
    let error = rejection(|value| {
        line_mut(value, "weapon/释/男/main")["members"]
            .as_array_mut()
            .unwrap()
            .remove(3);
    });

    // Assert
    assert!(error.contains("non-consecutive"), "{error}");
}

#[test]
fn duplicate_membership_is_rejected() {
    // Arrange / Act
    let error = rejection(|value| {
        let member = line_mut(value, "weapon/释/男/main")["members"][6].clone();
        line_mut(value, "weapon/释/男/天霜冥刃")["members"][0] = member;
    });

    // Assert
    assert!(error.contains("more than one line"), "{error}");
}

#[test]
fn a_ninety_cost_row_is_rejected() {
    // Arrange / Act
    let error = rejection(|value| {
        let mut row = value["costs"][0].clone();
        row["tier"] = 90.into();
        value["costs"].as_array_mut().unwrap().push(row);
    });

    // Assert
    assert!(error.contains("invalid upgrade cost"), "{error}");
}

#[test]
fn a_missing_cost_row_is_rejected() {
    // Arrange / Act
    let error = rejection(|value| {
        value["costs"].as_array_mut().unwrap().pop();
    });

    // Assert
    assert!(error.contains("no upgrade cost"), "{error}");
}

#[test]
fn lint_rejects_an_undeclared_stat_dip() {
    // Arrange / Act
    let error = rejection(|value| {
        value["lint_exceptions"].as_array_mut().unwrap().pop();
    });

    // Assert
    assert!(
        error.contains("lint:") && error.contains("decreases"),
        "{error}"
    );
}

#[test]
fn lint_rejects_an_exception_that_no_longer_occurs() {
    // Arrange / Act
    let error = rejection(|value| {
        value["lint_exceptions"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"from": "金鳞刀", "to": "金鳞刀", "stat": "life"}));
    });

    // Assert
    assert!(error.contains("no longer occur"), "{error}");
}

#[test]
fn a_member_declared_at_the_wrong_tier_is_rejected() {
    // Arrange: swap two hats of different lines' tiers is impossible, so
    // reuse the 100 template (level 100, not 92) as a tier-90 member.
    let mut value = production_json();
    let line = line_mut(&mut value, "hat/释/男/main");
    let members = line["members"].as_array_mut().unwrap();
    members.truncate(10);
    let catalogue_hat = items()
        .definitions()
        .find(|item| {
            item.kind.name == "hat"
                && item.requirements.profession == 1
                && item.requirements.gender == 1
                && item.requirements.level == 100
        })
        .expect("100级释家男帽");
    members[9] =
        serde_json::json!({"item": catalogue_hat.id, "name": catalogue_hat.name, "tier": 90});

    // Act
    let error = format!("{:#}", load(&value).expect_err("lint"));

    // Assert
    assert!(error.contains("not at tier"), "{error}");
}
