//! How far a pet may be enhanced comes with the login snapshot.
use flatbuffers::FlatBufferBuilder;
use xlqy_core::equipment_workshop::enhance_preview_of;
use xlqy_core::ItemInstance;
use xlqy_wire::decode::decode_s2c_frame;
use xlqy_wire::proto::wrapper::xlqy3::proto as p;

/// A login of somebody without any items, on a server with this limit; an old
/// one leaves it out.
fn login(pet_star_cap: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let snapshot = p::S2cWorldSnapshot::create(
        &mut b,
        &p::S2cWorldSnapshotArgs { pet_star_cap, ..Default::default() },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cWorldSnapshot,
            msg: Some(snapshot.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

#[test]
fn the_workshop_shows_the_limit_of_the_server() {
    // Arrange: a 神兽 with 14 stars.
    let pet = ItemInstance {
        name: "雪刃虎".into(),
        equippable: true,
        equip_slot: 8,
        item_class: 4,
        pet_level: 80,
        enchant: 14,
        ..Default::default()
    };

    // Act
    let shown = [16, 0].map(|cap| {
        let world = decode_s2c_frame(&login(cap)).expect("a snapshot");
        let step = enhance_preview_of(&world, Some(&pet));
        (step.current_star, step.star_cap)
    });

    // Assert: a server that does not say stops at 11.
    assert_eq!(shown, [(14, 16), (14, 11)]);
}
