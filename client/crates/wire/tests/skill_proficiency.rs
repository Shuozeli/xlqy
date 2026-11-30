use xlqy_core::WorldSnapshot;
use xlqy_wire::{apply_s2c_to_world, decode_s2c, proto::wrapper::xlqy3::proto as p};

fn loadout(exp: i32, level: u8) -> xlqy_wire::S2cKind {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let id = b.create_string("生活/挖矿");
    let name = b.create_string("采矿");
    let skill = p::SkillEntry::create(
        &mut b,
        &p::SkillEntryArgs {
            skill_id: Some(id),
            name: Some(name),
            level,
            exp,
            ..Default::default()
        },
    );
    let skills = b.create_vector(&[skill]);
    let list = p::S2cSkillList::create(
        &mut b,
        &p::S2cSkillListArgs {
            skills: Some(skills),
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cSkillList,
            msg: Some(list.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    decode_s2c(b.finished_data())
}

#[test]
fn gathering_proficiency_update_reaches_the_client_without_relogin() {
    // Arrange
    let mut world = WorldSnapshot::default();
    let event = loadout(400, 1);
    // Act
    let changed = apply_s2c_to_world(&mut world, &event);
    // Assert
    assert!(changed);
    assert_eq!((world.skills[0].level, world.skills[0].exp), (1, 400));
}

#[test]
fn successful_upgrade_resets_visible_proficiency_instead_of_retaining_stale_value() {
    // Arrange
    let mut world = WorldSnapshot::default();
    apply_s2c_to_world(&mut world, &loadout(400, 1));
    let event = loadout(0, 2);
    // Act
    let changed = apply_s2c_to_world(&mut world, &event);
    // Assert
    assert!(changed);
    assert_eq!((world.skills[0].level, world.skills[0].exp), (2, 0));
}
