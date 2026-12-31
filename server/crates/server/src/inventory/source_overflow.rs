//! `RecvSpcGetItem` overflow while the 仙侣助手 is running.
//!
//! `GameMain.cpp:2335-2377`: every `NM_SPC_GET_ITEM` (shop buys, floor pickups,
//! kill drops, gather/peel results, task rewards, vendor purchases, ...) first
//! tries `MergeItem`, then `PlaceItem`. If both fail and
//! `AutoForm->IsRunning()`, the client sends `销毁物品 <m_Name>` and deletes its
//! copy instead of pointing `m_Equip.m_PickItem` at it. No client message is
//! shown for the destroy. Gold never travels through this path
//! (`AddSpcGold`), so money is never destroyed.
//!
//! Server `DestroyItem` (`GameServer GameMain.cpp:14143-14163`) refuses only
//! under `m_ItemLock` or for an unexpired 藏珍阁 (`m_IbFlag`) item. A refused
//! node stays in `KsSpc::m_PickItem` while the client has already dropped its
//! pointer, i.e. a hidden pick node. In the remake (2026-12-31), task items
//! (`kind = 14`, e.g. 八仙元神) are also protected from silent destruction so a
//! full bag while the assistant is running never eats irreplaceable quest items.
use xlqy3_shared::models::{ItemSlot, SourceReceiptContext};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Overflow {
    /// Assistant stopped: the player holds the new node on the cursor.
    Cursor,
    /// Assistant running and `DestroyItem` accepts: the item is gone.
    Destroy,
    /// Assistant running but `DestroyItem` refuses: hidden `m_PickItem` node.
    HiddenRefused,
}

pub(super) fn classify(
    context: SourceReceiptContext,
    item: &ItemSlot,
    today: i32,
    is_task_item: bool,
) -> Overflow {
    if !context.assistant_running {
        return Overflow::Cursor;
    }
    if context.item_lock || is_task_item || (item.cash_shop && !super::is_expired(item, today)) {
        return Overflow::HiddenRefused;
    }
    Overflow::Destroy
}

#[cfg(test)]
mod tests {
    use super::super::{receive_source_item, SourceReceiveOutcome};
    use super::*;
    use crate::items::ItemCatalogue;
    use std::path::Path;
    use xlqy3_shared::models::Inventory;

    fn catalogue() -> ItemCatalogue {
        ItemCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
            .expect("source items")
    }

    /// A bag whose every slot holds an unmergeable (distinct expiry) stack.
    fn full_bag(catalogue: &ItemCatalogue) -> Inventory {
        let mut inventory = Inventory::default();
        for (index, destination) in inventory.bag.iter_mut().enumerate() {
            let mut item = catalogue.new_slot("小还丹", 1).unwrap();
            item.expires_at_day = 20_000 + index as i32;
            *destination = Some(item);
        }
        inventory.normalize_source_item_order();
        inventory
    }

    fn unmergeable(catalogue: &ItemCatalogue) -> ItemSlot {
        let mut item = catalogue.new_slot("小还丹", 2).unwrap();
        item.expires_at_day = 90_000;
        item
    }

    fn running() -> SourceReceiptContext {
        SourceReceiptContext {
            assistant_running: true,
            item_lock: false,
            ..SourceReceiptContext::default()
        }
    }

    #[test]
    fn full_bag_while_assistant_runs_destroys_the_new_item_and_keeps_the_cursor() {
        // Arrange
        let catalogue = catalogue();
        let mut inventory = full_bag(&catalogue);
        let held = catalogue.new_slot("小还丹", 7).unwrap();
        inventory.cursor = Some(held.clone());
        inventory.source_receipt_context = running();
        let bag_before = inventory.bag.clone();

        // Act
        let outcome = receive_source_item(&mut inventory, &catalogue, unmergeable(&catalogue));

        // Assert
        assert_eq!(outcome, Ok(SourceReceiveOutcome::Destroyed));
        assert_eq!(inventory.cursor.as_ref().map(|item| item.quantity), Some(7));
        assert!(inventory.pending_pick_items.is_empty());
        assert_eq!(inventory.bag, bag_before);
        assert_eq!(
            inventory.source_item_receipts.len(),
            1,
            "AddItemStat runs before the destroy"
        );
        assert_eq!(inventory.source_item_receipts[0].quantity, 2);
    }

    #[test]
    fn repeated_full_bag_receipts_while_running_never_accumulate_hidden_nodes() {
        // Arrange
        let catalogue = catalogue();
        let mut inventory = full_bag(&catalogue);
        inventory.source_receipt_context = running();

        // Act
        for _ in 0..5 {
            receive_source_item(&mut inventory, &catalogue, unmergeable(&catalogue)).unwrap();
        }

        // Assert
        assert!(inventory.cursor.is_none());
        assert!(inventory.pending_pick_items.is_empty());
    }

    #[test]
    fn full_bag_while_assistant_runs_still_merges_into_an_existing_stack() {
        // Arrange
        let catalogue = catalogue();
        let mut inventory = full_bag(&catalogue);
        inventory.source_receipt_context = running();
        let mut mergeable = catalogue.new_slot("小还丹", 3).unwrap();
        mergeable.expires_at_day = 20_000;

        // Act
        let outcome = receive_source_item(&mut inventory, &catalogue, mergeable);

        // Assert
        assert!(matches!(outcome, Ok(SourceReceiveOutcome::Bag(_))));
        assert!(inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.quantity == 4));
    }

    #[test]
    fn full_bag_with_assistant_stopped_keeps_the_cursor_behaviour() {
        // Arrange
        let catalogue = catalogue();
        let mut inventory = full_bag(&catalogue);

        // Act
        let outcome = receive_source_item(&mut inventory, &catalogue, unmergeable(&catalogue));

        // Assert
        assert_eq!(
            outcome,
            Ok(SourceReceiveOutcome::Cursor { hidden_before: 0 })
        );
        assert_eq!(inventory.cursor.as_ref().map(|item| item.quantity), Some(2));
    }

    #[test]
    fn item_lock_refuses_the_destroy_and_keeps_a_hidden_pick_node() {
        // Arrange
        let catalogue = catalogue();
        let mut inventory = full_bag(&catalogue);
        inventory.source_receipt_context = SourceReceiptContext {
            assistant_running: true,
            item_lock: true,
            ..SourceReceiptContext::default()
        };

        // Act
        let outcome = receive_source_item(&mut inventory, &catalogue, unmergeable(&catalogue));

        // Assert
        assert_eq!(outcome, Ok(SourceReceiveOutcome::DestroyRefused));
        assert!(inventory.cursor.is_none());
        assert_eq!(inventory.pending_pick_items.len(), 1);
    }

    #[test]
    fn unexpired_cash_shop_item_is_not_destroyed() {
        // Arrange
        let catalogue = catalogue();
        let mut item = catalogue.new_slot("小还丹", 1).unwrap();
        item.cash_shop = true;
        item.expires_at_day = 0;

        // Act
        let overflow = classify(running(), &item, 20_000, false);

        // Assert
        assert_eq!(overflow, Overflow::HiddenRefused);
    }

    #[test]
    fn expired_cash_shop_item_is_destroyed() {
        // Arrange
        let catalogue = catalogue();
        let mut item = catalogue.new_slot("小还丹", 1).unwrap();
        item.cash_shop = true;
        item.expires_at_day = 19_999;

        // Act
        let overflow = classify(running(), &item, 20_000, false);

        // Assert
        assert_eq!(overflow, Overflow::Destroy);
    }

    #[test]
    fn task_item_is_never_silently_destroyed_on_full_bag() {
        // Arrange
        let catalogue = catalogue();
        let mut inventory = full_bag(&catalogue);
        inventory.source_receipt_context = running();
        let spirit = catalogue.new_slot("韩湘子元神", 1).unwrap();

        // Act
        let outcome = receive_source_item(&mut inventory, &catalogue, spirit);

        // Assert
        assert_eq!(outcome, Ok(SourceReceiveOutcome::DestroyRefused));
        assert_eq!(inventory.pending_pick_items.len(), 1);
        assert_eq!(inventory.pending_pick_items[0].name, "韩湘子元神");
    }
}
