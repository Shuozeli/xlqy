//! Warm the destination of a teleport item during its 4 s 准备使用 wait.
//!
//! Using 七星符 and its kind starts the source item timer
//! (`SOURCE_ITEM_PREPARATION_MS`); only when it runs out does the server
//! move the character. The item scripts (`data/tasks/task_ir.json`,
//! `Task/物品/*.txt`) name one fixed map each (`LoadMap`), so the client
//! starts loading that map, as it already does near a portal
//! (`crate::net::prefetch_map`): the typed map frame, the minimap and, on
//! the desktop, the map's image packs.

/// Teleport item -> the one map its script loads. Items whose script picks
/// among several maps (土遁符) are left out. `teleport_table_matches_the_item_scripts`
/// checks this against the scripts.
const DESTINATIONS: &[(&str, &str)] = &[
    ("七宝卷轴", "花雨洞二层"),
    ("七宝神仙图", "花雨洞二层"),
    ("七星符", "七星洞二层"),
    ("五行卷轴", "五行山山洞三"),
    ("五行诀", "五行山山洞三"),
    ("原界珠", "七星洞"),
    ("英雄帖", "比武场"),
    ("试炼卷轴", "试炼幻境"),
    ("试炼诀", "试炼幻境"),
    ("霸王帖", "小比武场"),
];

/// The map a teleport item takes the character to, if it is one.
pub(crate) fn destination(item_name: &str) -> Option<&'static str> {
    DESTINATIONS
        .iter()
        .find(|(item, _)| *item == item_name)
        .map(|(_, map)| *map)
}

/// The 准备使用 timer of `item_name` started: warm its destination.
pub(crate) fn warm(item_name: &str) {
    if let Some(map) = destination(item_name) {
        crate::net::prefetch_map(map);
    }
}

#[cfg(test)]
mod tests {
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
}
