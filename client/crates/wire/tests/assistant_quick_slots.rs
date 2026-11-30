use xlqy_wire::{proto::wrapper::xlqy3::proto as p, *};

#[test]
fn quick_key_config_encoder_preserves_all_ten_indices() {
    // Arrange
    let slots = |start: u8, end: u8| {
        (start..end)
            .map(|index| AssistantSkillSlotState {
                quick_slot: Some(index),
                min_interval_ms: 3000,
                ..Default::default()
            })
            .collect()
    };
    let config = AssistantConfigState {
        attack_skills: slots(0, 6),
        support_skills: slots(6, 10),
        ..Default::default()
    };
    // Act
    let bytes = encode_assistant_config(1, 0, 0, 0, 3, &config);
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    let update = wrapper.msg_as_c2s_assistant_update_config().unwrap();
    // Assert
    assert_eq!(update.config_version(), 3);
    let config = update.config().unwrap();
    let indices: Vec<_> = config
        .attack_skills()
        .unwrap()
        .iter()
        .chain(config.support_skills().unwrap().iter())
        .map(|slot| {
            assert!(slot.skill_id().unwrap_or("").is_empty());
            slot.quick_slot()
        })
        .collect();
    assert_eq!(indices, (0..10).collect::<Vec<_>>());
}

#[test]
fn authoritative_quick_key_decode_does_not_drop_f10_or_an_empty_slot() {
    // Arrange
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let slots: Vec<_> = [0, 9, 255, 10]
        .into_iter()
        .map(|index| {
            p::AssistantSkillSlot::create(
                &mut builder,
                &p::AssistantSkillSlotArgs {
                    quick_slot: index,
                    disabled: index == 255,
                    ..Default::default()
                },
            )
        })
        .collect();
    let slots = builder.create_vector(&slots);
    let config = p::AssistantConfig::create(
        &mut builder,
        &p::AssistantConfigArgs {
            attack_skills: Some(slots),
            ..Default::default()
        },
    );
    let changed = p::S2cAssistantConfigChanged::create(
        &mut builder,
        &p::S2cAssistantConfigChangedArgs {
            config_version: 3,
            config_revision: 9,
            validated_config: Some(config),
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cAssistantConfigChanged,
            msg: Some(changed.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    // Act
    let decoded = decode_s2c(builder.finished_data());
    // Assert
    let S2cKind::AssistantConfigChanged {
        config_version,
        config_revision,
        validated_config,
    } = decoded
    else {
        panic!("wrong message")
    };
    assert_eq!((config_version, config_revision), (3, 9));
    assert_eq!(
        validated_config
            .attack_skills
            .iter()
            .map(|slot| slot.quick_slot)
            .collect::<Vec<_>>(),
        vec![Some(0), Some(9), None, Some(10)]
    ); // malformed 10 stays invalid for the editor gate
    assert!(validated_config.attack_skills[2].disabled);
}
