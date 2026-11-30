use xlqy_wire::proto::wrapper::xlqy3::proto as p;
use xlqy_wire::{
    decode_s2c, encode_assistant_config, AssistantConfigState, AssistantSkillSlotState, S2cKind,
};

#[test]
fn debug_combat_config_uses_v3_quick_keys_for_attack_and_support() {
    // Arrange
    let (request, runtime_revision, config_revision) = (1, 2, 3);
    // Act
    let bytes =
        xlqy_wire::encode_assistant_combat_config(request, runtime_revision, config_revision);
    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    let update = wrapper.msg_as_c2s_assistant_update_config().unwrap();
    assert_eq!(
        update.config_version(),
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION
    );
    let config = update.config().unwrap();
    for (slots, index, interval) in [
        (config.attack_skills().unwrap(), 0, 3_000),
        (config.support_skills().unwrap(), 6, 30_000),
    ] {
        assert_eq!(slots.len(), 1);
        let slot = slots.get(0);
        assert_eq!(slot.quick_slot(), index);
        assert_eq!(slot.min_interval_ms(), interval);
        assert!(slot.skill_id().unwrap_or("").is_empty());
    }
}

fn config(attacks: usize) -> AssistantConfigState {
    let slots = |count, prefix| {
        (0..count)
            .map(|index| AssistantSkillSlotState {
                skill_id: format!("{prefix}-{index}"),
                min_interval_ms: (index as u32 + 1) * 1_000,
                ..Default::default()
            })
            .collect()
    };
    AssistantConfigState {
        attack_skills: slots(attacks, "attack"),
        support_skills: slots(4, "support"),
        ..Default::default()
    }
}

#[test]
fn original_six_and_legacy_four_attack_slots_encode_without_truncation() {
    for (count, disabled) in [(4, false), (6, false), (6, true)] {
        // Arrange
        let mut expected = config(count);
        expected.attack_skills[1].disabled = disabled;
        expected.support_skills[2].disabled = disabled;
        // Act
        let bytes = encode_assistant_config(1, 2, 3, 4, 1, &expected);
        // Assert
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
        let update = wrapper.msg_as_c2s_assistant_update_config().unwrap();
        let value = update.config().unwrap();
        for (actual, expected) in [
            (value.attack_skills().unwrap(), &expected.attack_skills),
            (value.support_skills().unwrap(), &expected.support_skills),
        ] {
            assert_eq!(actual.len(), expected.len());
            for (index, slot) in expected.iter().enumerate() {
                assert_eq!(actual.get(index).skill_id(), Some(slot.skill_id.as_str()));
                assert_eq!(actual.get(index).min_interval_ms(), slot.min_interval_ms);
                assert_eq!(actual.get(index).disabled(), slot.disabled);
            }
        }
    }
}

#[test]
fn original_six_and_legacy_four_attack_slots_decode_without_truncation() {
    for (count, disabled) in [(4, false), (6, false), (6, true)] {
        // Arrange: independently build the server-to-client config broadcast.
        let mut expected = config(count);
        expected.attack_skills[1].disabled = disabled;
        expected.support_skills[2].disabled = disabled;
        let mut builder = flatbuffers::FlatBufferBuilder::new();
        let mut slots = |values: &[AssistantSkillSlotState]| {
            let offsets = values
                .iter()
                .map(|value| {
                    let id = builder.create_string(&value.skill_id);
                    p::AssistantSkillSlot::create(
                        &mut builder,
                        &p::AssistantSkillSlotArgs {
                            disabled: value.disabled,
                            skill_id: Some(id),
                            min_interval_ms: value.min_interval_ms,
                            ..Default::default()
                        },
                    )
                })
                .collect::<Vec<_>>();
            builder.create_vector(&offsets)
        };
        let attack_skills = slots(&expected.attack_skills);
        let support_skills = slots(&expected.support_skills);
        let value = p::AssistantConfig::create(
            &mut builder,
            &p::AssistantConfigArgs {
                attack_skills: Some(attack_skills),
                support_skills: Some(support_skills),
                ..Default::default()
            },
        );
        let changed = p::S2cAssistantConfigChanged::create(
            &mut builder,
            &p::S2cAssistantConfigChangedArgs {
                config_revision: 12,
                config_version: 1,
                validated_config: Some(value),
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
        match decoded {
            S2cKind::AssistantConfigChanged {
                config_revision,
                validated_config,
                ..
            } => {
                assert_eq!(config_revision, 12);
                assert_eq!(validated_config, expected);
            }
            _ => panic!("expected typed config broadcast"),
        }
    }
}
