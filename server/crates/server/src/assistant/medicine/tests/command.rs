use super::super::*;
use xlqy3_shared::models::{C2sMsg, Inventory, ItemContainer, ItemSlot};

#[test]
fn changed_or_empty_slot_never_uses_a_different_item() {
    for change in [
        "none",
        "name",
        "identity",
        "unassigned-identity",
        "quantity",
        "removed",
        "invalid-slot",
        "equip",
    ] {
        // Arrange
        let mut inventory = Inventory::default();
        let mut request = ItemUse {
            container: ItemContainer::Bag,
            slot: 0,
            item_name: "小还丹".into(),
            source_instance_id: 123,
        };
        let mut item = ItemSlot {
            name: "小还丹".into(),
            quantity: 2,
            source_instance_id: 123,
            ..ItemSlot::default()
        };
        match change {
            "name" => item.name = "大还丹".into(),
            "identity" => item.source_instance_id = 456,
            "unassigned-identity" => {
                item.source_instance_id = 0;
                request.source_instance_id = 0;
            }
            "quantity" => item.quantity = 0,
            "invalid-slot" => request.slot = u16::MAX,
            "equip" => request.container = ItemContainer::Equip,
            _ => {}
        }
        if change != "removed" {
            inventory.bag[0] = Some(item);
        }
        // Act
        let command = request.command(&inventory);
        // Assert
        if change == "none" {
            assert!(matches!(
                command,
                Some(C2sMsg::UseItem {
                    container: ItemContainer::Bag,
                    slot: 0
                })
            ));
        } else {
            assert!(command.is_none(), "{change}");
        }
    }
}

#[test]
fn stack_quantity_change_does_not_invalidate_remaining_same_instance() {
    // Arrange
    let mut inventory = Inventory::default();
    inventory.quick[1] = Some(ItemSlot {
        name: "小还丹".into(),
        quantity: 1,
        source_instance_id: 123,
        ..ItemSlot::default()
    });
    let request = ItemUse {
        container: ItemContainer::Quick,
        slot: 1,
        item_name: "小还丹".into(),
        source_instance_id: 123,
    };
    // Act
    let command = request.command(&inventory);
    // Assert
    assert!(matches!(
        command,
        Some(C2sMsg::UseItem {
            container: ItemContainer::Quick,
            slot: 1
        })
    ));
}
