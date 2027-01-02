//! Shared source `GetItem` selection and stale-slot validation for assistant
//! item use. Policies decide *when* and *which name*; the ordinary UseItem
//! transaction still owns whether the selected item can actually be used.

use xlqy3_shared::models::{C2sMsg, Inventory, ItemContainer};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Selection {
    pub(crate) container: ItemContainer,
    pub(crate) slot: u16,
    pub(crate) item_name: String,
    pub(crate) source_instance_id: u64,
}

impl Selection {
    /// Reject a stale slot instead of using whatever replacement item now
    /// occupies it. Source inventory pointers have equivalent identity.
    pub(crate) fn command(&self, inventory: &Inventory) -> Option<C2sMsg> {
        let slots = match self.container {
            ItemContainer::Bag => &inventory.bag,
            ItemContainer::Quick => &inventory.quick,
            _ => return None,
        };
        let item = slots.get(usize::from(self.slot))?.as_ref()?;
        if self.source_instance_id == 0
            || item.quantity == 0
            || item.name != self.item_name
            || item.source_instance_id != self.source_instance_id
        {
            return None;
        }
        Some(C2sMsg::UseItem {
            container: self.container,
            slot: self.slot,
        })
    }
}

/// Source `GetItem`: exact name, bag before quick, source linked-list order.
pub(crate) fn select_exact(inventory: &Inventory, item_name: &str) -> Option<Selection> {
    for (container, slots) in [
        (ItemContainer::Bag, &inventory.bag),
        (ItemContainer::Quick, &inventory.quick),
    ] {
        let selected = inventory
            .source_ordered_indices(container)
            .into_iter()
            .find_map(|index| {
                slots[index]
                    .as_ref()
                    .filter(|item| item.quantity >= 1 && item.name == item_name)
                    .map(|item| (index, item))
            });
        let Some((index, item)) = selected else {
            continue;
        };
        return Some(Selection {
            container,
            slot: u16::try_from(index).ok()?,
            item_name: item.name.clone(),
            source_instance_id: item.source_instance_id,
        });
    }
    None
}
