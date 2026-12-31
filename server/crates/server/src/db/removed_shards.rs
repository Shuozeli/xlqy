//! 神器碎片 and 仙器碎片 that bosses gave out until 2026-12-28 although 3.0
//! has no use for them. The owner decided to delete them without anything in
//! return; nothing gives them any more, so later loads find none.

use crate::task_ir::REMOVED_V3_SHARD_ITEMS;
use xlqy3_shared::models::{ItemSlot, PlayerState};

/// Deletes every shard the character holds. Run before the inventory is
/// normalized, which then forgets the places of the deleted items.
pub(super) fn delete(player: &mut PlayerState) -> bool {
    let shard = |item: &ItemSlot| REMOVED_V3_SHARD_ITEMS.contains(&item.name.as_str());
    let inventory = &mut player.inventory;
    let slots = inventory
        .equip
        .iter_mut()
        .chain(inventory.bag.iter_mut())
        .chain(inventory.quick.iter_mut())
        .chain(inventory.craft.iter_mut())
        .chain(inventory.sale.iter_mut())
        .chain(inventory.store.iter_mut())
        .chain(inventory.trade.iter_mut())
        .chain(std::iter::once(&mut inventory.cursor));
    let mut deleted = 0;
    for slot in slots {
        if let Some(item) = slot.take_if(|item| shard(item)) {
            deleted += u32::from(item.quantity);
        }
    }
    if inventory.pending_pick_items.iter().any(shard) {
        inventory.pending_pick_items.retain(|item| !shard(item));
    }
    if deleted > 0 {
        tracing::info!(deleted, "removed shards deleted from a loaded character");
    }
    deleted > 0
}

#[cfg(test)]
mod tests {
    use super::super::{decode_player, encode_player};
    use super::*;

    fn item(name: &str, quantity: u16) -> Option<ItemSlot> {
        Some(ItemSlot {
            name: name.into(),
            quantity,
            bound: true,
            ..ItemSlot::default()
        })
    }

    #[test]
    fn loading_a_character_deletes_its_shards_and_nothing_else() {
        // Arrange
        let mut player = PlayerState::default();
        player.name = "甲".into();
        player.inventory.bag[0] = item("神器碎片", 3);
        player.inventory.bag[1] = item("强化宝石", 5);
        player.inventory.bag[2] = item("70级神器碎片", 1);
        player.inventory.store[0] = item("70级仙器碎片", 2);
        player.inventory.store[1] = item("金原石碎片", 4);
        let saved = encode_player(&player).unwrap();

        // Act
        let (loaded, changed) = decode_player(&saved).unwrap();
        let (_, changed_again) = decode_player(&encode_player(&loaded).unwrap()).unwrap();

        // Assert
        let left = loaded.inventory.bag.iter().chain(loaded.inventory.store.iter());
        let left: Vec<_> = left.flatten().map(|item| (item.name.as_str(), item.quantity)).collect();
        assert_eq!(left, [("强化宝石", 5), ("金原石碎片", 4)]);
        assert!(changed && !changed_again);
    }
}
