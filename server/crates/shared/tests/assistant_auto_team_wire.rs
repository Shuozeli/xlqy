use xlqy3_shared::{
    encode::{decode_c2s, decode_s2c, encode_c2s, encode_s2c},
    models::*,
    proto::wrapper::xlqy3::proto as p,
};

#[test]
fn auto_team_roundtrips_without_changing_other_basic_flags() {
    for auto_team in [false, true] {
        // Arrange
        let expected = StoredAssistantConfig {
            auto_team,
            auto_mount: !auto_team,
            ..Default::default()
        };
        let update = C2sMsg::AssistantUpdateConfig {
            client_request_id: 9,
            run_id: 7,
            expected_runtime_revision: 3,
            expected_config_revision: 17,
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            config: expected.clone(),
        };

        // Act
        let encoded = encode_c2s(&update);
        let decoded = decode_c2s(&encoded).unwrap();

        // Assert
        assert!(
            matches!(decoded, C2sMsg::AssistantUpdateConfig { config, .. } if config == expected)
        );
        let root = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&encoded).unwrap();
        let wire = root
            .msg_as_c2s_assistant_update_config()
            .unwrap()
            .config()
            .unwrap();
        assert_eq!(wire.auto_team(), auto_team);
        assert_eq!(wire.auto_mount(), !auto_team);

        // Act: the server-authored broadcast uses the same independent scalar.
        let broadcast = S2cMsg::AssistantConfigChanged {
            config_revision: 18,
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            validated_config: expected.clone(),
            changed_at_server_ms: 123,
        };
        let decoded = decode_s2c(&encode_s2c(&broadcast)).unwrap();

        // Assert
        assert!(
            matches!(decoded, S2cMsg::AssistantConfigChanged { validated_config, .. } if validated_config == expected)
        );
    }
}
