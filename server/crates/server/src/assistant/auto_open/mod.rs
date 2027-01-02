//! Original `Assistant.cpp::AutoOpenItem` selection policy. Execution remains
//! in the session so the ordinary authoritative `UseItem` transaction owns
//! scripts, rewards, cooldowns, persistence, and client publications.

use super::item_use::select_exact;
use xlqy3_shared::models::Inventory;

pub(crate) use super::item_use::Selection;

pub(crate) const PACKAGE_PRIORITY: [&str; 11] = [
    "小破包",
    "大破包",
    "小布包",
    "大布包",
    "小麻包",
    "大麻包",
    "初级药包",
    "二级药包",
    "三级药包",
    "四级药包",
    "五级药包",
];

/// Select exactly one source package. The outer name loop preserves the
/// hard-coded source priority; `GetItem` checks bag before quick slots for each
/// name. `m_CarryItem.GetCount()` is occupied bag entries, not quantities.
/// The source gate `> 40` (Assistant.cpp:999) is the whole original bag
/// (Equip.cpp:154), so it is compared with the ordinary bag here.
pub(crate) fn select(enabled: bool, inventory: &Inventory) -> Option<Selection> {
    if !enabled || inventory.bag.iter().flatten().count() > Inventory::BAG_SLOTS {
        return None;
    }
    for item_name in PACKAGE_PRIORITY {
        if let Some(selection) = select_exact(inventory, item_name) {
            return Some(selection);
        }
    }
    None
}

/// How long a package that did not open is left alone.
const REST_AFTER_REFUSAL_MS: u64 = 30_000;

impl super::Runtime {
    /// The package is still there after the attempt. Without a rest the
    /// attempt would be repeated on every callback, and as it comes before
    /// fighting and roaming the character would do nothing else.
    pub(crate) fn package_stayed_closed(&mut self, now_ms: u64) {
        self.packages_rest_until_ms = now_ms.saturating_add(REST_AFTER_REFUSAL_MS);
    }

    pub(super) fn may_open_packages(&self, now_ms: u64) -> bool {
        now_ms >= self.packages_rest_until_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use xlqy3_shared::models::{C2sMsg, ItemContainer, ItemSlot};

    fn item(name: &str, source_instance_id: u64) -> ItemSlot {
        ItemSlot {
            name: name.into(),
            quantity: 1,
            source_instance_id,
            ..Default::default()
        }
    }

    #[test]
    fn source_name_priority_precedes_container_and_bag_precedes_quick_for_one_name() {
        // Arrange
        let mut inventory = Inventory::default();
        inventory.bag[9] = Some(item("大破包", 90));
        inventory.quick[4] = Some(item("小破包", 40));
        inventory.bag[7] = Some(item("小破包", 70));
        inventory.normalize_source_item_order();

        // Act
        let selected = select(true, &inventory).unwrap();

        // Assert: 小破包 beats 大破包, then bag beats quick for 小破包.
        assert_eq!(selected.item_name, "小破包");
        assert_eq!(selected.container, ItemContainer::Bag);
        assert_eq!(selected.slot, 7);
        assert_eq!(selected.source_instance_id, 70);
    }

    #[test]
    fn disabled_assistant_skips_every_package() {
        // Arrange
        let mut inventory = Inventory::default();
        inventory.quick[0] = Some(item("小破包", 99));
        inventory.normalize_source_item_order();

        // Act
        let selected = select(false, &inventory);

        // Assert
        assert!(selected.is_none());
    }

    #[test]
    fn forty_one_bag_entries_still_open_packages_in_the_200_slot_bag() {
        // Arrange: the source `> 40` gate is the original 40-slot bag's capacity.
        let mut inventory = Inventory::default();
        inventory.quick[0] = Some(item("小破包", 99));
        for index in 0..41 {
            inventory.bag[index] = Some(item("占位物", index as u64 + 1));
        }
        inventory.normalize_source_item_order();

        // Act
        let selected = select(true, &inventory);

        // Assert
        assert_eq!(
            selected.map(|s| s.item_name.to_string()).as_deref(),
            Some("小破包")
        );
    }

    #[test]
    fn selected_source_identity_must_still_occupy_the_slot_at_dispatch() {
        // Arrange
        let mut inventory = Inventory::default();
        inventory.bag[3] = Some(item("小破包", 31));
        inventory.normalize_source_item_order();
        let selected = select(true, &inventory).unwrap();

        // Act
        let command = selected.command(&inventory);
        inventory.bag[3] = Some(item("小破包", 32));
        let stale = selected.command(&inventory);

        // Assert
        assert!(matches!(
            command,
            Some(C2sMsg::UseItem {
                container: ItemContainer::Bag,
                slot: 3,
            })
        ));
        assert!(stale.is_none());
    }

    #[test]
    fn every_hard_coded_source_package_resolves_to_a_usable_catalogue_item() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = crate::items::ItemCatalogue::load(&data).unwrap();

        // Act
        let resolved = PACKAGE_PRIORITY
            .iter()
            .map(|name| catalogue.definition(name))
            .collect::<Vec<_>>();

        // Assert
        assert_eq!(resolved.len(), PACKAGE_PRIORITY.len());
        for (name, definition) in PACKAGE_PRIORITY.into_iter().zip(resolved) {
            let definition = definition.unwrap_or_else(|| panic!("missing source package {name}"));
            assert!(!definition.kind.equipment, "{name} cannot use UseItem");
            assert!(
                definition.behavior.script_file.is_some(),
                "{name} must retain its source use script"
            );
        }
    }
}
