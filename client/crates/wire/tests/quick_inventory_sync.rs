use xlqy_core::world::{ItemDef, ItemInstance, WorldSnapshot};
use xlqy_wire::{apply_s2c_to_world, decode_s2c, proto::wrapper::xlqy3::proto as p};

fn inventory_frame(quantity: u16) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let name = b.create_string("测试药品");
    let empty = p::ItemSlot::create(&mut b, &p::ItemSlotArgs::default());
    let item = p::ItemSlot::create(
        &mut b,
        &p::ItemSlotArgs {
            name: Some(name),
            quantity,
            kind: p::ItemKind::ItemFood,
            ..Default::default()
        },
    );
    let quick = b.create_vector(&[
        empty,
        empty,
        empty,
        if quantity > 0 { item } else { empty },
        empty,
    ]);
    let inv = p::Inventory::create(
        &mut b,
        &p::InventoryArgs {
            quick: Some(quick),
            ..Default::default()
        },
    );
    let update = p::S2cInventory::create(
        &mut b,
        &p::S2cInventoryArgs {
            inventory: Some(inv),
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cInventory,
            msg: Some(update.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

#[test]
fn live_quick_update_keeps_sparse_slot_quantity_and_catalogue_identity() {
    // Arrange
    let mut world = WorldSnapshot::default();
    std::sync::Arc::make_mut(&mut world.item_defs).push(ItemDef {
        name: "测试药品".into(),
        definition_id: "item/test-medicine".into(),
        ..Default::default()
    });
    let event = decode_s2c(&inventory_frame(7));
    // Act
    let changed = apply_s2c_to_world(&mut world, &event);
    // Assert
    assert!(changed);
    assert_eq!(world.quick_items.len(), 1);
    let item = &world.quick_items[0];
    assert_eq!((item.i, item.qty), (3, 7));
    assert_eq!(item.definition_id, "item/test-medicine");
    assert!(item.usable);
}

#[test]
fn empty_live_quick_update_clears_consumed_or_removed_item() {
    // Arrange
    let mut world = WorldSnapshot::default();
    world.quick_items.push(ItemInstance {
        i: 3,
        name: "测试药品".into(),
        qty: 1,
        ..Default::default()
    });
    let event = decode_s2c(&inventory_frame(0));
    // Act
    let changed = apply_s2c_to_world(&mut world, &event);
    // Assert
    assert!(changed);
    assert!(world.quick_items.is_empty());
}

#[test]
fn live_quick_quantity_replaces_previous_count_without_duplicates() {
    // Arrange
    let mut world = WorldSnapshot::default();
    world.quick_items.push(ItemInstance {
        i: 3,
        name: "测试药品".into(),
        qty: 7,
        ..Default::default()
    });
    let event = decode_s2c(&inventory_frame(6));
    // Act
    apply_s2c_to_world(&mut world, &event);
    // Assert
    assert_eq!(world.quick_items.len(), 1);
    assert_eq!(world.quick_items[0].qty, 6);
}
