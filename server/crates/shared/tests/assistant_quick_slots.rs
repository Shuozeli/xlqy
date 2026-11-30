use xlqy3_shared::{
    encode::{decode_c2s, decode_s2c, encode_c2s, encode_s2c},
    models::*,
};

fn config() -> StoredAssistantConfig {
    let slots = |start: u8, count: u8| {
        (start..start + count)
            .map(|index| StoredAssistantSkillSlot {
                quick_slot: Some(index),
                disabled: index == 4,
                min_interval_ms: 3000 + u32::from(index),
                ..Default::default()
            })
            .collect()
    };
    StoredAssistantConfig {
        attack_skills: slots(0, 6),
        support_skills: slots(6, 4),
        ..Default::default()
    }
}

#[test]
fn client_update_round_trips_all_ten_quick_keys_and_empty_slots() {
    // Arrange
    let mut expected = config();
    expected.attack_skills[1].quick_slot = None;
    expected.attack_skills[1].disabled = true;
    let message = C2sMsg::AssistantUpdateConfig {
        client_request_id: 1,
        run_id: 0,
        expected_runtime_revision: 2,
        expected_config_revision: 3,
        config_version: 3,
        config: expected.clone(),
    };
    // Act
    let decoded = decode_c2s(&encode_c2s(&message)).unwrap();
    // Assert
    assert!(
        matches!(decoded, C2sMsg::AssistantUpdateConfig { config_version: 3, config, .. } if config == expected)
    );
}

#[test]
fn server_broadcast_preserves_key_indices_without_resolving_skill_ids() {
    // Arrange
    let expected = config();
    let message = S2cMsg::AssistantConfigChanged {
        config_revision: 8,
        config_version: 3,
        validated_config: expected.clone(),
        changed_at_server_ms: 100,
    };
    // Act
    let decoded = decode_s2c(&encode_s2c(&message)).unwrap();
    // Assert
    assert!(
        matches!(decoded, S2cMsg::AssistantConfigChanged { config_version: 3, validated_config, .. } if validated_config == expected)
    );
}

#[test]
fn out_of_range_key_reaches_validation_without_clamping_to_a_valid_key() {
    for index in [10, 254] {
        // Arrange
        let mut configured = config();
        configured.attack_skills[0].quick_slot = Some(index);
        let message = C2sMsg::AssistantUpdateConfig {
            client_request_id: 1,
            run_id: 0,
            expected_runtime_revision: 0,
            expected_config_revision: 0,
            config_version: 3,
            config: configured,
        };
        // Act
        let decoded = decode_c2s(&encode_c2s(&message)).unwrap();
        // Assert
        assert!(
            matches!(decoded, C2sMsg::AssistantUpdateConfig { config, .. }
            if config.attack_skills[0].quick_slot == Some(index))
        );
    }
}
