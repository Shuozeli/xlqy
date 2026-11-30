use xlqy_core::*;

#[test]
fn carried_bag_item_emits_authoritative_quick_transfer() {
    // Arrange
    let mut model = UiModel::default();
    model.carried = Some(Carried {
        source: SlotRef::Bag(7),
        item: ItemRef {
            name: "金创药".into(),
            server_idx: 7,
            ..Default::default()
        },
    });
    // Act
    let actions = reduce(
        &mut model,
        UiEvent::SlotClicked {
            slot: SlotRef::QuickItem(3),
            occupant: None,
        },
    );
    // Assert
    assert_eq!(
        actions,
        vec![ServerAction::MoveItem {
            from: SlotRef::Bag(7),
            to: SlotRef::QuickItem(3)
        }]
    );
    assert!(model.carried.is_none());
}

#[test]
fn carried_quick_item_can_return_to_bag() {
    // Arrange
    let mut model = UiModel::default();
    model.carried = Some(Carried {
        source: SlotRef::QuickItem(3),
        item: ItemRef::default(),
    });
    // Act
    let actions = reduce(
        &mut model,
        UiEvent::SlotClicked {
            slot: SlotRef::Bag(7),
            occupant: None,
        },
    );
    // Assert
    assert_eq!(
        actions,
        vec![ServerAction::MoveItem {
            from: SlotRef::QuickItem(3),
            to: SlotRef::Bag(7)
        }]
    );
    assert!(model.carried.is_none());
}

#[test]
fn quick_occupant_is_resolved_from_authoritative_slot_index() {
    // Arrange
    let mut world = WorldSnapshot::default();
    world.quick_items.push(ItemInstance {
        i: 3,
        name: "金创药".into(),
        qty: 4,
        ..Default::default()
    });
    // Act
    let occupant = slot_occupant(&world, SlotRef::QuickItem(3));
    // Assert
    let occupant = occupant.expect("quick item must be pickable");
    assert_eq!(
        (occupant.name.as_str(), occupant.qty, occupant.server_idx),
        ("金创药", 4, 3)
    );
}
