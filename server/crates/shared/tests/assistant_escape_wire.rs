use xlqy3_shared::{
    assistant_escape::Config,
    encode::{decode_c2s, decode_s2c, encode_c2s, encode_s2c},
    models::*,
    proto::wrapper::xlqy3::proto as p,
};

fn config(bits: u8) -> StoredAssistantConfig {
    StoredAssistantConfig {
        escape: Config {
            enabled: bits & 1 != 0,
            green: bits & 2 != 0,
            blue: bits & 4 != 0,
            purple: bits & 8 != 0,
            gold: bits & 16 != 0,
        },
        ..Default::default()
    }
}

#[test]
fn update_envelope_does_not_drop_or_swap_escape_configuration() {
    for bits in 0..32 {
        // Arrange
        let expected = config(bits);
        let message = C2sMsg::AssistantUpdateConfig {
            client_request_id: 9,
            run_id: 0,
            expected_runtime_revision: 0,
            expected_config_revision: 17,
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            config: expected.clone(),
        };
        // Act
        let bytes = encode_c2s(&message);
        let decoded = decode_c2s(&bytes).unwrap();
        // Assert
        assert!(
            matches!(decoded, C2sMsg::AssistantUpdateConfig { config, .. } if config == expected)
        );
        let root = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
        let actual = root
            .msg_as_c2s_assistant_update_config()
            .unwrap()
            .config()
            .unwrap()
            .escape()
            .unwrap();
        assert_eq!(actual.enabled(), bits & 1 != 0);
        assert_eq!(actual.green(), bits & 2 != 0);
        assert_eq!(actual.blue(), bits & 4 != 0);
        assert_eq!(actual.purple(), bits & 8 != 0);
        assert_eq!(actual.gold(), bits & 16 != 0);
    }
}

#[test]
fn broadcast_envelope_preserves_disabled_escape_edits() {
    for bits in 0..32 {
        // Arrange
        let expected = config(bits);
        let message = S2cMsg::AssistantConfigChanged {
            config_revision: 17,
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            validated_config: expected.clone(),
            changed_at_server_ms: 456,
        };
        // Act
        let bytes = encode_s2c(&message);
        let decoded = decode_s2c(&bytes).unwrap();
        // Assert
        assert!(
            matches!(decoded, S2cMsg::AssistantConfigChanged { validated_config, .. } if validated_config == expected)
        );
        let root = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&bytes).unwrap();
        let actual = root
            .msg_as_s2c_assistant_config_changed()
            .unwrap()
            .validated_config()
            .unwrap()
            .escape()
            .unwrap();
        assert_eq!(actual.enabled(), bits & 1 != 0);
        assert_eq!(actual.green(), bits & 2 != 0);
        assert_eq!(actual.blue(), bits & 4 != 0);
        assert_eq!(actual.purple(), bits & 8 != 0);
        assert_eq!(actual.gold(), bits & 16 != 0);
    }
}

#[test]
fn durable_profile_preserves_all_escape_choices() {
    for bits in 0..32 {
        // Arrange
        let profile = AssistantProfile {
            config_revision: 19,
            config: config(bits),
            ..Default::default()
        };
        // Act
        let restored: AssistantProfile =
            serde_json::from_slice(&serde_json::to_vec(&profile).unwrap()).unwrap();
        // Assert
        assert_eq!(restored, profile);
    }
}

#[test]
fn auto_mount_is_independent_from_escape_and_meditation_switches() {
    // Arrange
    let expected = StoredAssistantConfig {
        auto_mount: true,
        ..Default::default()
    };
    let message = C2sMsg::AssistantUpdateConfig {
        client_request_id: 1,
        run_id: 0,
        expected_runtime_revision: 0,
        expected_config_revision: 0,
        config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
        config: expected.clone(),
    };
    // Act
    let bytes = encode_c2s(&message);
    let decoded = decode_c2s(&bytes).unwrap();
    // Assert
    assert!(matches!(decoded, C2sMsg::AssistantUpdateConfig { config, .. } if config == expected));
    let root = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
    let config = root
        .msg_as_c2s_assistant_update_config()
        .unwrap()
        .config()
        .unwrap();
    assert!(config.auto_mount());
    assert!(!config.escape().unwrap().enabled());
    assert!(!config.meditation().unwrap().enabled());
}

#[test]
fn new_protection_phases_have_distinct_binary_values_and_do_not_decode_as_idle() {
    for (phase, expected) in [
        (AssistantRuntimePhase::Meditating, 10),
        (AssistantRuntimePhase::Escaping, 11),
    ] {
        // Arrange
        let message = S2cMsg::AssistantStateChanged {
            run_checkbox_checked: false,
            run_id: 1,
            runtime_revision: 2,
            config_revision: 3,
            phase,
            reason: AssistantRuntimeStopReason::None,
            target_entity_id: String::new(),
            current_skill_id: String::new(),
            changed_at_server_ms: 4,
        };
        // Act
        let bytes = encode_s2c(&message);
        let decoded = decode_s2c(&bytes).unwrap();
        // Assert
        assert!(
            matches!(decoded, S2cMsg::AssistantStateChanged { phase: actual, .. } if actual == phase)
        );
        let root = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&bytes).unwrap();
        assert_eq!(
            root.msg_as_s2c_assistant_state_changed().unwrap().phase().0,
            expected
        );
    }
}
