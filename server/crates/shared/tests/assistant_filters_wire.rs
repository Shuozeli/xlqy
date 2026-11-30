use xlqy3_shared::{
    encode::{decode_c2s, decode_s2c, encode_c2s, encode_s2c},
    models::*,
};

#[test]
fn source_switch_memo_and_unresolved_legacy_survive_both_network_directions_and_storage() {
    for enabled in [None, Some(false), Some(true)] {
        // Arrange
        let config = StoredAssistantConfig {
            activities: [
                StoredAssistantActivityKind::Pickup,
                StoredAssistantActivityKind::Combat,
                StoredAssistantActivityKind::Gather,
                StoredAssistantActivityKind::Mine,
            ]
            .map(|kind| StoredAssistantActivityConfig {
                kind,
                enabled: false,
                filter: StoredAssistantTargetFilter {
                    name_filter_enabled: enabled,
                    include_exact_names: vec![
                        "矿石".into(),
                        "".into(),
                        "矿石".into(),
                        " A,B ".into(),
                        "".into(),
                    ],
                    ..Default::default()
                },
            })
            .to_vec(),
            ..Default::default()
        };
        let update = C2sMsg::AssistantUpdateConfig {
            client_request_id: 17,
            run_id: 0,
            expected_runtime_revision: 0,
            expected_config_revision: 31,
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            config: config.clone(),
        };
        let changed = S2cMsg::AssistantConfigChanged {
            config_revision: 32,
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            validated_config: config.clone(),
            changed_at_server_ms: 100,
        };
        let profile = AssistantProfile {
            config_revision: 32,
            config: config.clone(),
            ..Default::default()
        };
        // Act: JSON here is versioned durable storage only, not a game response.
        let incoming = decode_c2s(&encode_c2s(&update)).unwrap();
        let outgoing = decode_s2c(&encode_s2c(&changed)).unwrap();
        let reloaded: AssistantProfile =
            serde_json::from_slice(&serde_json::to_vec(&profile).unwrap()).unwrap();
        // Assert
        assert!(
            matches!(incoming, C2sMsg::AssistantUpdateConfig { config: actual, .. } if actual == config)
        );
        assert!(
            matches!(outgoing, S2cMsg::AssistantConfigChanged { validated_config: actual, .. } if actual == config)
        );
        assert_eq!(reloaded, profile);
    }
}
