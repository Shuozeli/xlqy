//! Move complete stacks in a single world job. Never swap with an unrelated
//! destination or publish a partially transferred selection.
use super::*;

pub(crate) fn store_batch(
    inventory: &mut Inventory,
    catalogue: &ItemCatalogue,
    deposit: bool,
    picks: &[(u16, u64)],
) -> InventoryResult<()> {
    validate_geometry(inventory)?;
    if picks.is_empty() || picks.len() > Inventory::STORE_BATCH_LIMIT {
        return Err(InventoryError("invalid-store-batch"));
    }
    let (from, to) = if deposit {
        (ItemContainer::Bag, ItemContainer::Store)
    } else {
        (ItemContainer::Store, ItemContainer::Bag)
    };
    let mut seen = std::collections::BTreeSet::new();
    for &(index, guard) in picks {
        let item = slot(inventory, from, index)?
            .as_ref()
            .ok_or(InventoryError("stale-selection"))?;
        if !seen.insert(index) || guard == 0 || item.discard_guard() != guard {
            return Err(InventoryError("stale-selection"));
        }
        if item.item_uid != 0 {
            return Err(InventoryError("v3-stalled-equip-must-reclaim-to-bag"));
        }
        catalogue
            .validate_slot(item)
            .map_err(|_| InventoryError("invalid-source-item"))?;
        validate_destination(to, item, catalogue)?;
    }
    // Detach each touched page at most once, even for a full page.
    let mut next = inventory.clone();
    next.normalize_source_item_order();
    for &(index, _) in picks {
        let moving = slot_mut(&mut next, from, index)?
            .take()
            .ok_or(InventoryError("stale-selection"))?;
        next.note_source_item_removed(moving.source_instance_id);
        let targets = slots_mut(&mut next, to)?;
        let merge = targets
            .occupied()
            .find(|(_, dest)| dest.item_uid == 0 && can_merge(dest, &moving))
            .map(|(i, _)| i);
        if let Some(index) = merge {
            targets[index].as_mut().unwrap().quantity += moving.quantity;
        } else {
            let empty = targets
                .iter()
                .position(Option::is_none)
                .ok_or(InventoryError("no-batch-space"))?;
            let id = moving.source_instance_id;
            targets[empty] = Some(moving);
            next.note_source_item_appended(to, id);
        }
    }
    slots_mut(&mut next, from)?.release_empty_pages();
    *inventory = next;
    Ok(())
}
