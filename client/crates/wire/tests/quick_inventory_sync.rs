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

fn patch(revision: u32, cells: &[(p::ItemContainer, u16, u16)]) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let name = b.create_string("测试药品");
    let mut changes = Vec::new();
    for &(container, slot, quantity) in cells {
        let item = (quantity != 0).then(|| {
            p::ItemSlot::create(
                &mut b,
                &p::ItemSlotArgs {
                    name: Some(name),
                    quantity,
                    ..Default::default()
                },
            )
        });
        changes.push(p::InventoryChange::create(
            &mut b,
            &p::InventoryChangeArgs {
                container,
                slot,
                item,
            },
        ));
    }
    let changes = b.create_vector(&changes);
    let update = p::S2cInventory::create(
        &mut b,
        &p::S2cInventoryArgs {
            changes: Some(changes),
            revision,
            gold: 55,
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
fn patch_moves_across_pages_and_removes_only_named_slots() {
    use p::ItemContainer as C;
    let mut world = WorldSnapshot::default();
    std::sync::Arc::make_mut(&mut world.item_defs).push(ItemDef {
        name: "测试药品".into(),
        definition_id: "item/test-medicine".into(),
        ..Default::default()
    });
    apply_s2c_to_world(&mut world, &decode_s2c(&inventory_frame(7)));
    let first = patch(
        1,
        &[
            (C::Bag, 999, 1),
            (C::Bag, 256, 1),
            (C::Store, 1999, 2),
            (C::Bag, 255, 3),
            (C::Cursor, 0, 4),
        ],
    );
    assert!(apply_s2c_to_world(&mut world, &decode_s2c(&first)));
    assert_eq!(
        world.bag.iter().map(|it| it.i).collect::<Vec<_>>(),
        [255, 256, 999]
    );
    assert_eq!(world.store[0].definition_id, "item/test-medicine");
    assert_eq!(world.cursor.as_ref().unwrap().qty, 4);
    let second = patch(
        2,
        &[
            (C::Store, 1999, 0),
            (C::Bag, 999, 3),
            (C::Cursor, 0, 0),
            (C::Bag, 255, 0),
        ],
    );
    assert!(apply_s2c_to_world(&mut world, &decode_s2c(&second)));
    assert_eq!(world.char.gold, 55);
    assert!(world.store.is_empty() && world.cursor.is_none());
    assert_eq!(
        world
            .bag
            .iter()
            .map(|it| (it.i, it.qty))
            .collect::<Vec<_>>(),
        [(256, 1), (999, 3)]
    );
    assert_eq!(world.quick_items[0].qty, 7);
}
#[test]
fn malformed_gapped_or_repeated_patches_never_partly_apply() {
    use p::ItemContainer as C;
    for bad in [
        patch(2, &[]),
        patch(1, &[(C::Quick, 3, 0), (C::Store, 2000, 1)]),
        patch(1, &[(C::Quick, 3, 0), (C::Quick, 3, 5)]),
        patch(0, &[]),
        patch(1, &[(C::Bag, 1000, 1)]),
    ] {
        let mut world = WorldSnapshot::default();
        let full = decode_s2c(&inventory_frame(7));
        apply_s2c_to_world(&mut world, &full);
        apply_s2c_to_world(&mut world, &decode_s2c(&bad));
        assert_eq!(world.quick_items[0].qty, 7);
        assert_eq!(world.char.gold, 0);
        let first = decode_s2c(&patch(1, &[(C::Quick, 3, 0)]));
        apply_s2c_to_world(&mut world, &first);
        assert_eq!(world.quick_items[0].qty, 7);
        assert_eq!(world.chat_log.len(), 1);
        apply_s2c_to_world(&mut world, &full);
        apply_s2c_to_world(&mut world, &first);
        assert!(world.quick_items.is_empty());
        apply_s2c_to_world(&mut world, &decode_s2c(&patch(1, &[(C::Quick, 3, 5)])));
        assert!(world.quick_items.is_empty());
    }
}
