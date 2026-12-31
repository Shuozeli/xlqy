use super::item_instance::item_instance_from_slot;
use super::*;
use flatbuffers::FlatBufferBuilder;

fn equippable(kind: p::ItemKind) -> bool {
    let mut builder = FlatBufferBuilder::new();
    let name = builder.create_string("物品");
    let slot = p::ItemSlot::create(
        &mut builder,
        &p::ItemSlotArgs {
            name: Some(name),
            quantity: 1,
            kind,
            ..Default::default()
        },
    );
    builder.finish(slot, None);
    let slot = flatbuffers::root::<p::ItemSlot>(builder.finished_data()).unwrap();
    item_instance_from_slot(0, slot).unwrap().equippable
}

#[test]
fn only_equipment_mounts_and_pets_are_equippable() {
    // Arrange
    let kinds = (0..=p::ItemKind::ItemObj.0).map(p::ItemKind);

    // Act
    let found: Vec<_> = kinds.filter(|kind| equippable(*kind)).collect();

    // Assert: the gem is the first kind that is not.
    let expected: Vec<_> = (0..p::ItemKind::ItemGem.0).map(p::ItemKind).collect();
    assert_eq!(found, expected);
}
