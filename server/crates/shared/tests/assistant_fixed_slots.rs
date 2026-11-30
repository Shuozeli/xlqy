use xlqy3_shared::proto::wrapper::xlqy3::proto as p;
use xlqy3_shared::{
    encode::{decode_c2s, encode_c2s, encode_s2c},
    models::*,
};

fn config() -> StoredAssistantConfig {
    let slots = |count| {
        (0..count)
            .map(|i| StoredAssistantSkillSlot {
                disabled: i == 1 || i == 2,
                skill_id: if i == 1 {
                    String::new()
                } else {
                    format!("skill-{i}")
                },
                min_interval_ms: 3000 + i,
                ..Default::default()
            })
            .collect()
    };
    StoredAssistantConfig {
        attack_skills: slots(6),
        support_skills: slots(4),
        ..Default::default()
    }
}

#[test]
fn server_c2s_round_trip_keeps_disabled_empty_and_sixth_slots() {
    // Arrange
    let expected = config();
    let command = C2sMsg::AssistantUpdateConfig {
        client_request_id: 1,
        run_id: 0,
        expected_runtime_revision: 0,
        expected_config_revision: 0,
        config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
        config: expected.clone(),
    };
    let bytes = encode_c2s(&command);
    // Act
    let result = decode_c2s(&bytes).unwrap();
    // Assert
    assert!(
        matches!(result, C2sMsg::AssistantUpdateConfig { config_version: ASSISTANT_CONFIG_SCHEMA_VERSION, config, .. } if config == expected)
    );
}

#[test]
fn server_broadcast_keeps_every_fixed_slot_field() {
    // Arrange
    let expected = config();
    let message = S2cMsg::AssistantConfigChanged {
        config_revision: 12,
        config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
        validated_config: expected.clone(),
        changed_at_server_ms: 100,
    };
    // Act
    let bytes = encode_s2c(&message);
    // Assert: independently read the generated wire representation.
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&bytes).unwrap();
    let changed = wrapper.msg_as_s2c_assistant_config_changed().unwrap();
    assert_eq!(changed.config_version(), ASSISTANT_CONFIG_SCHEMA_VERSION);
    let config = changed.validated_config().unwrap();
    for (actual, expected) in [
        (config.attack_skills().unwrap(), &expected.attack_skills),
        (config.support_skills().unwrap(), &expected.support_skills),
    ] {
        assert_eq!(actual.len(), expected.len());
        for (index, slot) in expected.iter().enumerate() {
            assert_eq!(actual.get(index).disabled(), slot.disabled);
            assert_eq!(actual.get(index).skill_id(), Some(slot.skill_id.as_str()));
            assert_eq!(actual.get(index).min_interval_ms(), slot.min_interval_ms);
        }
    }
}
