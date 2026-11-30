use xlqy3_shared::{
    assistant_chat::Config,
    encode::{decode_c2s, decode_s2c, encode_c2s, encode_s2c},
    models::*,
};

fn config(channel: u8) -> StoredAssistantConfig {
    StoredAssistantConfig {
        chat: Config {
            enabled: false,
            channel,
            interval_seconds: 10,
            lines: vec!["甲".into(), "".into(), "甲".into()],
        },
        ..Default::default()
    }
}
#[test]
fn config_update_round_trip_keeps_all_five_channels_and_ordered_lines() {
    for channel in 0..5 {
        // Arrange
        let expected = config(channel);
        let message = C2sMsg::AssistantUpdateConfig {
            client_request_id: 1,
            run_id: 0,
            expected_runtime_revision: 0,
            expected_config_revision: 0,
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            config: expected.clone(),
        };
        // Act
        let decoded = decode_c2s(&encode_c2s(&message)).unwrap();
        // Assert
        assert!(matches!(decoded,C2sMsg::AssistantUpdateConfig {config,..} if config==expected));
    }
}
#[test]
fn config_broadcast_does_not_drop_disabled_chat_edits() {
    // Arrange
    let expected = config(4);
    let message = S2cMsg::AssistantConfigChanged {
        config_revision: 7,
        config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
        validated_config: expected.clone(),
        changed_at_server_ms: 100,
    };
    // Act
    let decoded = decode_s2c(&encode_s2c(&message)).unwrap();
    // Assert
    assert!(
        matches!(decoded,S2cMsg::AssistantConfigChanged {validated_config,..} if validated_config==expected)
    );
}
#[test]
fn durable_profile_keeps_lines_but_not_session_timer() {
    // Arrange
    let profile = AssistantProfile {
        config: config(2),
        ..Default::default()
    };
    // Act: offline durable JSON is not a network response.
    let restored: AssistantProfile =
        serde_json::from_slice(&serde_json::to_vec(&profile).unwrap()).unwrap();
    // Assert
    assert_eq!(profile, restored);
}
