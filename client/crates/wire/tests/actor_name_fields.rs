//! `KmObj::DrawName` suffix inputs (`m_Owner`, `m_WuXing`, `m_Pk`) survive
//! both typed entity paths: incremental `NpcView` and full `SnapEntity`.
use flatbuffers::FlatBufferBuilder;
use xlqy_wire::decode::{decode_s2c, decode_s2c_frame, S2cKind};
use xlqy_wire::proto::wrapper::xlqy3::proto as p;

fn spawned_pet_frame() -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let id = b.create_string("entity/pet/张三");
    let name = b.create_string("小白");
    let owner = b.create_string("张三");
    let species = b.create_string("齐天大圣");
    let skin = b.create_string("冬之仙子");
    let npc = p::NpcView::create(
        &mut b,
        &p::NpcViewArgs {
            id: Some(id),
            name: Some(name),
            entity_kind: p::EntityKind::Pet,
            element: p::WuXing::Fire,
            pk: 2,
            owner_name: Some(owner),
            pet_species: Some(species),
            transmog_skin: Some(skin),
            ..Default::default()
        },
    );
    let spawned = p::S2cNpcSpawned::create(&mut b, &p::S2cNpcSpawnedArgs { npc: Some(npc) });
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cNpcSpawned,
            msg: Some(spawned.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

fn snapshot_with_summon_frame() -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let id = b.create_string("entity/summon/召唤者");
    let name = b.create_string("冬灵霜华");
    let kind = b.create_string("summon");
    let owner = b.create_string("召唤者");
    let entity = p::SnapEntity::create(
        &mut b,
        &p::SnapEntityArgs {
            id: Some(id),
            name: Some(name),
            kind: Some(kind),
            owner_name: Some(owner),
            element: p::WuXing::Metal,
            pk: 1,
            ..Default::default()
        },
    );
    let entities = b.create_vector(&[entity]);
    let snapshot = p::S2cWorldSnapshot::create(
        &mut b,
        &p::S2cWorldSnapshotArgs {
            entities: Some(entities),
            ..Default::default()
        },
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
fn an_npc_view_pet_keeps_its_owner_element_and_pk() {
    // Arrange
    let frame = spawned_pet_frame();

    // Act
    let decoded = decode_s2c(&frame);

    // Assert
    let S2cKind::NpcChanged(entity) = decoded else {
        panic!("pet spawn must decode as a typed entity upsert");
    };
    assert_eq!(entity.kind, "pet");
    assert_eq!(entity.name, "小白");
    assert_eq!(entity.owner_name, "张三");
    assert_eq!(entity.pet_species, "齐天大圣");
    assert_eq!(entity.transmog_skin, "冬之仙子");
    assert_eq!(entity.wu_xing, 4, "semantic Fire is source 火 index 4");
    assert_eq!(entity.pk, 2);
}

#[test]
fn a_snapshot_summon_keeps_its_owner_element_and_pk() {
    // Arrange
    let frame = snapshot_with_summon_frame();

    // Act
    let world = decode_s2c_frame(&frame).expect("world snapshot frame");

    // Assert
    let summon = &world.entities[0];
    assert_eq!(summon.kind, "summon");
    assert_eq!(summon.name, "冬灵霜华");
    assert_eq!(summon.owner_name, "召唤者");
    assert_eq!(summon.wu_xing, 1, "semantic Metal is source 金 index 1");
    assert_eq!(summon.pk, 1);
}

#[test]
fn a_snapshot_pet_keeps_its_pet_species_and_transmog_skin() {
    let mut b = FlatBufferBuilder::new();
    let id = b.create_string("entity/pet/李四");
    let name = b.create_string("小乖乖");
    let kind = b.create_string("pet");
    let owner = b.create_string("李四");
    let species = b.create_string("齐天大圣");
    let skin = b.create_string("冬之仙子");
    let entity = p::SnapEntity::create(
        &mut b,
        &p::SnapEntityArgs {
            id: Some(id),
            name: Some(name),
            kind: Some(kind),
            owner_name: Some(owner),
            pet_species: Some(species),
            transmog_skin: Some(skin),
            ..Default::default()
        },
    );
    let entities = b.create_vector(&[entity]);
    let snapshot = p::S2cWorldSnapshot::create(
        &mut b,
        &p::S2cWorldSnapshotArgs {
            entities: Some(entities),
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cWorldSnapshot,
            msg: Some(snapshot.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);

    let world = decode_s2c_frame(b.finished_data()).expect("world snapshot frame");
    let pet = &world.entities[0];
    assert_eq!(pet.kind, "pet");
    assert_eq!(pet.name, "小乖乖");
    assert_eq!(pet.owner_name, "李四");
    assert_eq!(pet.pet_species, "齐天大圣");
    assert_eq!(pet.transmog_skin, "冬之仙子");
}
