#![cfg(test)]
//! Every window that paints item slots must also paint the original hover hint.
//!
//! The original has exactly one rule, repeated verbatim in each item window:
//! `OnMouseMove` stores the slot under the cursor in `m_HintItem`, and `Draw`
//! ends with `if (m_HintItem) m_HintItem->DrawHint(m_X, m_Y)`. See
//! `Equip.cpp:328/169`, `Trade.cpp:196/155`, `Shop.cpp:172/123`,
//! `BuyItem.cpp:125/87`, `ItemShop.cpp:146/99`, `Store.cpp:122`,
//! `SeeItem.cpp:76/72`, `SaleItem.cpp:227`, `Combined.cpp:149`.
//!
//! A surface that paints items without wiring the hint loses it silently — the
//! shop, storage and inspect windows all shipped that way. This ratchet fails
//! when a new item surface repeats the omission, or an existing one drops it.

use std::path::Path;

/// Source files that render item slots through the shared painter.
fn surfaces_painting_items(root: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(directory) = stack.pop() {
        for entry in std::fs::read_dir(&directory).expect("readable screen_ui tree") {
            let path = entry.expect("readable entry").path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("readable source");
            // The declaring module and its own tests are not item surfaces.
            let relative = path
                .strip_prefix(root)
                .expect("inside screen_ui")
                .to_string_lossy()
                .replace('\\', "/");
            if relative.starts_with("inventory/") || relative.contains("tests") {
                continue;
            }
            if text.contains("paint_item(") || text.contains("inventory::paint_item(") {
                found.push((relative, text));
            }
        }
    }
    found.sort_by(|left, right| left.0.cmp(&right.0));
    found
}

#[test]
fn every_item_surface_paints_the_source_hover_hint() {
    // Arrange
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/screen_ui");
    let surfaces = surfaces_painting_items(&root);
    assert!(
        surfaces.len() >= 5,
        "scanner found no item surfaces, so it can no longer protect anything: {:?}",
        surfaces.iter().map(|(name, _)| name).collect::<Vec<_>>()
    );

    // Act: a surface satisfies the rule through the shared accumulator, or by
    // painting the hint directly the way inventory's own view does.
    let missing: Vec<&String> = surfaces
        .iter()
        .filter(|(_, text)| !(text.contains("ItemHint") || text.contains("paint_item_tooltip")))
        .map(|(name, _)| name)
        .collect();

    // Assert
    assert!(
        missing.is_empty(),
        "these windows paint item slots but never paint the original DrawHint \
         hover hint: {missing:?}"
    );
}
