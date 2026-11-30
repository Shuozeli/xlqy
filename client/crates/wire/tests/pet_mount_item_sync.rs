//! Pet/mount progression values (灵泉 buff, 宠物资质, 坐骑升阶) and the source
//! `m_Date` expiry arrive on the
//! FlatBuffers item slot and reach the world's equipment.
use xlqy_core::world::WorldSnapshot;
use xlqy_wire::{apply_s2c_to_world, decode_s2c, proto::wrapper::xlqy3::proto as p};

fn inventory_frame() -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let empty = p::ItemSlot::create(&mut b, &p::ItemSlotArgs::default());
    let mount_name = b.create_string("灵风");
    let mount = p::ItemSlot::create(
        &mut b,
        &p::ItemSlotArgs {
            name: Some(mount_name),
            quantity: 1,
            kind: p::ItemKind::ItemMount,
            mount_tier: 7,
            ..Default::default()
        },
    );
    let pet_name = b.create_string("雪刃虎");
    let pet = p::ItemSlot::create(
        &mut b,
        &p::ItemSlotArgs {
            name: Some(pet_name),
            quantity: 1,
            kind: p::ItemKind::ItemPet,
            pet_life: 500,
            expires_at_day: 20_800,
            pet_spring_expires_day: 20_783,
            pet_spring_heal: 500,
            pet_spring_interval_secs: 5,
            pet_aptitude: 6,
            ..Default::default()
        },
    );
    let mut equip = vec![empty; 8];
    equip.push(mount);
    equip.push(pet);
    let equip = b.create_vector(&equip);
    let inv = p::Inventory::create(
        &mut b,
        &p::InventoryArgs {
            equip: Some(equip),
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
fn equipment_carries_the_spring_buff_expiry_aptitude_and_mount_tier() {
    // Arrange
    let mut world = WorldSnapshot::default();
    let event = decode_s2c(&inventory_frame());

    // Act
    let changed = apply_s2c_to_world(&mut world, &event);

    // Assert
    assert!(changed);
    let mount = world.equip.iter().find(|item| item.name == "灵风").expect("mount");
    let pet = world.equip.iter().find(|item| item.name == "雪刃虎").expect("pet");
    assert_eq!(mount.mount_tier, 7);
    assert_eq!(pet.pet_aptitude, 6);
    assert_eq!(pet.expires_at_day, 20_800);
    assert_eq!(
        (
            pet.pet_spring_expires_day,
            pet.pet_spring_heal,
            pet.pet_spring_interval_secs
        ),
        (20_783, 500, 5)
    );
}
