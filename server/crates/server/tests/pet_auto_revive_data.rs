//! 宠物自动复活卷轴 replaced 宠物忠诚卷轴 (docs/pet-mount-progression.md
//! §11): no game data may still hand out or sell the retired scroll.

/// The retired original item; saves holding it are renamed on load.
const RETIRED_SCROLL: &str = "宠物忠诚卷轴";

/// Every string in `value` equal to `needle`, with its JSON path.
fn string_hits(value: &serde_json::Value, needle: &str, path: String, hits: &mut Vec<String>) {
    match value {
        serde_json::Value::String(text) if text.contains(needle) => hits.push(path),
        serde_json::Value::Array(values) => {
            for (index, child) in values.iter().enumerate() {
                string_hits(child, needle, format!("{path}[{index}]"), hits);
            }
        }
        serde_json::Value::Object(fields) => {
            for (key, child) in fields {
                string_hits(child, needle, format!("{path}.{key}"), hits);
            }
        }
        _ => {}
    }
}

#[test]
fn no_game_data_gives_or_sells_the_retired_scroll() {
    // Arrange: the JSON game data (data/i18n holds translations of the
    // pinned original catalogue, data/items/catalogue.fbs is that catalogue;
    // items/shops.json is the exact original shop export, in which
    // items/shop_changes.json replaces the scroll).
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut files = Vec::new();
    let mut pending = vec![data.clone()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).expect("data dir") {
            let path = entry.expect("entry").path();
            if path.is_dir() && path.file_name().is_some_and(|name| name != "i18n") {
                pending.push(path);
            } else if path.extension().is_some_and(|ext| ext == "json")
                && !path.ends_with("items/shops.json")
            {
                files.push(path);
            }
        }
    }

    // Act
    let mut hits = Vec::new();
    for path in &files {
        let raw = std::fs::read_to_string(path).expect("read data file");
        if !raw.contains(RETIRED_SCROLL) {
            continue;
        }
        let value: serde_json::Value = serde_json::from_str(&raw).expect("data JSON");
        let relative = path.strip_prefix(&data).unwrap().display().to_string();
        string_hits(&value, RETIRED_SCROLL, relative, &mut hits);
    }

    // Assert: only the art/rules donor of the new extension item and the
    // shop replacement remain.
    assert!(
        files.len() > 50,
        "data walk found only {} files",
        files.len()
    );
    hits.sort();
    assert_eq!(hits.len(), 2, "{hits:?}");
    assert!(
        hits[0].starts_with("items/extension_items.json.items[") && hits[0].ends_with("].base"),
        "{hits:?}"
    );
    assert_eq!(hits[1], "items/shop_changes.json.replaced[0].item");
}
