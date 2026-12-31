use std::collections::{BTreeMap, BTreeSet};

use super::*;

#[test]
fn teleport_items_name_their_destination_map() {
    // Act
    let found = [destination("七星符"), destination("土遁符"), destination("金疮药")];

    // Assert
    assert_eq!(found, [Some("七星洞二层"), None, None]);
}

#[test]
fn teleport_table_matches_the_item_scripts() {
    // Arrange: every item script with LoadMap calls, and their maps.
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../data/tasks/task_ir.json");
    let ir: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let mut scripts: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for script in ir["server_scripts"].as_array().unwrap() {
        let id = script["id"].as_str().unwrap();
        let Some(item) = id.strip_prefix("task\\物品\\").and_then(|s| s.strip_suffix(".txt")) else {
            continue;
        };
        for call in script["instructions"].as_array().unwrap() {
            if call["op"] == "host_call" && call["host_name"] == "LoadMap" {
                let file = call["arguments"][0]["value"].as_str().unwrap();
                let map = file.rsplit('\\').next().unwrap().trim_end_matches(".map");
                scripts.entry(item.to_owned()).or_default().insert(map.to_owned());
            }
        }
    }

    // Act
    let single: BTreeMap<&str, &str> = scripts
        .iter()
        .filter(|(_, maps)| maps.len() == 1)
        .map(|(item, maps)| (item.as_str(), maps.iter().next().unwrap().as_str()))
        .collect();
    let table: BTreeMap<&str, &str> = DESTINATIONS.iter().copied().collect();

    // Assert
    assert_eq!(table, single);
    assert!(DESTINATIONS.iter().all(|(_, map)| crate::package_assets::map_file(map).is_some()));
}
