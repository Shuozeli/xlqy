//! `BoxScroll.gd` lists the items that work on the thing in the 生活技能 box
//! and the kinds each one takes. The scripts of the server are the truth.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

/// Weapons, armour and rings are 0–6, a mount is 7, a pet is 8.
type Kinds = (i64, i64);

fn read(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    std::fs::read_to_string(root.join(path)).expect(path)
}

/// The kinds an item script lets through; `None` when it asks for no kind.
fn kinds_of(script: &str) -> Option<Kinds> {
    let refused = script.split("If($K").nth(1)?.split(')').next()?;
    Some(match refused {
        "!=7" => (7, 7),
        "!=8" => (8, 8),
        ">=8" => (0, 7),
        ">>8" => (0, 8),
        other => panic!("a new way to ask for the kind: {other}"),
    })
}

/// Every item script that reads the box, with its text; without the old
/// scrolls that the server turns into gems when a character comes in.
fn box_scripts() -> BTreeMap<String, String> {
    let gems = read("data/items/equipment_inlay.json");
    let ir: Value = serde_json::from_str(&read("data/tasks/task_ir.json")).expect("scripts");
    let scripts = ir["server_scripts"].as_array().expect("server scripts");
    scripts
        .iter()
        .filter_map(|script| {
            let path = script["virtual_path"].as_str()?;
            let name = path.split("\\物品\\").nth(1)?.strip_suffix(".txt")?;
            if gems.contains(&format!("\"legacy_scroll\": \"{name}\"")) {
                return None;
            }
            let text: String = script["instructions"]
                .as_array()?
                .iter()
                .filter_map(|line| line["raw"].as_str())
                .collect();
            let text = text.replace(char::is_whitespace, "");
            text.contains("GetCombItem").then(|| (name.into(), text))
        })
        .collect()
}

/// `SCROLLS` of the page: item → kinds and the names it changes.
fn page_scrolls() -> BTreeMap<String, (Kinds, Vec<String>)> {
    let page = read("mobile/godot/scripts/BoxScroll.gd");
    let table = page.split("const SCROLLS := {").nth(1).expect("SCROLLS");
    let table = table.split("\n}").next().expect("end of SCROLLS");
    table
        .lines()
        .filter_map(|line| line.trim().split_once(": "))
        .map(|(name, rule)| {
            let kinds = match rule.trim_end_matches(',') {
                "GEAR" => (0, 8),
                "NO_PET" => (0, 7),
                rule if rule.starts_with("[MOUNT, MOUNT") => (7, 7),
                rule if rule.starts_with("[PET, PET") => (8, 8),
                other => panic!("{name}: {other}"),
            };
            let names = rule.split('"').skip(1).step_by(2).map(String::from);
            (name.trim_matches('"').into(), (kinds, names.collect()))
        })
        .collect()
}

#[test]
fn the_bag_asks_what_every_box_scroll_is_for() {
    // Arrange
    let scripts = box_scripts();

    // Act
    let page = page_scrolls();

    // Assert
    assert!(scripts.len() >= 30, "only {} scripts found", scripts.len());
    assert!(
        scripts.keys().eq(page.keys()),
        "scripts {:?}, page {:?}",
        scripts.keys(),
        page.keys()
    );
}

#[test]
fn the_bag_offers_the_things_the_script_takes() {
    // Arrange
    let scripts = box_scripts();

    // Act
    let page = page_scrolls();

    // Assert
    for (name, (kinds, wanted)) in page {
        let script = &scripts[&name];
        if let Some(taken) = kinds_of(script) {
            assert_eq!(kinds, taken, "{name}");
        }
        let named: Vec<_> = script
            .split("CompString($Name,\"")
            .skip(1)
            .filter_map(|rest| rest.split('"').next())
            .collect();
        assert_eq!(wanted, named, "{name}");
    }
}
