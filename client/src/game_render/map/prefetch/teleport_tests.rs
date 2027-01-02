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
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/scripts/task/物品");
    let mut scripts: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("xlqy") {
            continue;
        }
        let item = path.file_stem().unwrap().to_str().unwrap().to_owned();
        let text = std::fs::read_to_string(&path).unwrap();
        for part in text.split("LoadMap(\"").skip(1) {
            if let Some((raw, _)) = part.split_once('"') {
                let unescaped = raw.replace("\\\\", "\\");
                let map = unescaped.rsplit('\\').next().unwrap().trim_end_matches(".map");
                scripts.entry(item.clone()).or_default().insert(map.to_owned());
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
