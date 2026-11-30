use crate::{ItemDef, ItemInstance, ItemKind};
use std::collections::HashMap;

/// Assistant.cpp AddItemList/AddItemToCombBox: quick items before carry items,
/// deduplicated by exact display name. Never guess a definition from an icon.
pub fn append_item_choices(
    names: &mut [Vec<String>; 4],
    quick: &[ItemInstance],
    bag: &[ItemInstance],
    definitions: &[ItemDef],
) {
    let definitions: HashMap<_, _> = definitions
        .iter()
        .map(|def| (def.definition_id.as_str(), def))
        .collect();
    for item in quick.iter().chain(bag) {
        if item.definition_id.is_empty() {
            continue;
        }
        let Some(def) = definitions.get(item.definition_id.as_str()) else {
            continue;
        };
        let matches = [
            def.kind == ItemKind::Food && def.stats.life > 0,
            def.kind == ItemKind::Food && def.stats.thew > 0,
            def.kind == ItemKind::Food && def.stats.mana > 0,
            def.kind == ItemKind::PetFood,
        ];
        for (names, matches) in names.iter_mut().zip(matches) {
            if matches && !names.contains(&item.name) {
                names.push(item.name.clone());
            }
        }
    }
}
