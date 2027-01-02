//! Login payload (2026-11-22): every empty slot of the ~250 fixed inventory
//! slots refers to one shared empty `ItemSlot` table. Readers decode exactly
//! the same inventory; the frame is a fraction of its former size.

use xlqy3_shared::encode::{decode_s2c, encode_s2c};
use xlqy3_shared::models::{Inventory, ItemSlot, S2cMsg};

fn inventory_message(inv: Inventory) -> S2cMsg {
    S2cMsg::Inventory {
        inv,
        gold: 100,
        store_gold: 0,
        item_gold: 0,
        cloth_appearance: 0,
        weapon_appearance: 0,
        cloth_class_override: 0,
        weapon_class_override: 0,
        aura_tint: 0,
    }
}

fn starter_inventory() -> Inventory {
    let mut inv = Inventory::default();
    inv.bag[0] = Some(ItemSlot {
        name: "红升散".into(),
        quantity: 20,
        ..Default::default()
    });
    inv.bag[7] = Some(ItemSlot {
        name: "新手大礼包".into(),
        quantity: 1,
        ..Default::default()
    });
    inv
}

#[test]
fn inventory_with_shared_empty_slots_decodes_unchanged() {
    // Arrange
    let message = inventory_message(starter_inventory());

    // Act
    let decoded = decode_s2c(&encode_s2c(&message)).unwrap();

    // Assert
    let (S2cMsg::Inventory { inv: sent, .. }, S2cMsg::Inventory { inv: got, .. }) =
        (&message, &decoded)
    else {
        panic!("not an inventory: {decoded:?}");
    };
    assert_eq!(format!("{:?}", got.bag), format!("{:?}", sent.bag));
    assert_eq!(format!("{:?}", got.equip), format!("{:?}", sent.equip));
    assert_eq!(format!("{:?}", got.store), format!("{:?}", sent.store));
}

#[test]
fn mostly_empty_inventory_frame_stays_small() {
    // Arrange
    let message = inventory_message(starter_inventory());

    // Act
    let frame = encode_s2c(&message);

    // Assert: 13 KB before the shared empty slot.
    assert!(frame.len() < 4_000, "inventory frame is {} bytes", frame.len());
}
