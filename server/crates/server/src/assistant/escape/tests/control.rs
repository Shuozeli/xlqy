use crate::assistant::{handle_control_command, Phase, Runtime};
use xlqy3_shared::{assistant_escape::Config, models::*};

#[test]
fn normal_config_handler_saves_and_broadcasts_escape_without_starting() {
    // Arrange
    let mut profile = AssistantProfile::default();
    let mut runtime = Runtime::default();
    let expected = StoredAssistantConfig {
        escape: Config {
            enabled: false,
            green: false,
            blue: true,
            purple: false,
            gold: true,
        },
        ..Default::default()
    };
    let command = C2sMsg::AssistantUpdateConfig {
        client_request_id: 5,
        run_id: 0,
        expected_runtime_revision: 0,
        expected_config_revision: 0,
        config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
        config: expected.clone(),
    };
    // Act
    let messages =
        handle_control_command(&command, &mut profile, &mut runtime, &mut 0, 100).unwrap();
    // Assert
    assert_eq!(profile.config, expected);
    assert_eq!(profile.config_revision, 1);
    assert_eq!(runtime.phase, Phase::Idle);
    assert!(messages.iter().any(|message| matches!(message,
        S2cMsg::AssistantConfigChanged { config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            config_revision: 1, validated_config, .. } if validated_config == &expected)));
}

#[test]
fn old_version_or_stale_revision_cannot_clear_saved_escape_choices() {
    for (version, revision) in [(4, 7), (ASSISTANT_CONFIG_SCHEMA_VERSION, 6)] {
        // Arrange
        let mut profile = AssistantProfile {
            config_revision: 7,
            ..Default::default()
        };
        profile.config.escape.enabled = true;
        profile.config.escape.purple = true;
        let before = profile.clone();
        let mut runtime = Runtime::default();
        let command = C2sMsg::AssistantUpdateConfig {
            client_request_id: 1,
            run_id: 0,
            expected_runtime_revision: 0,
            expected_config_revision: revision,
            config_version: version,
            config: Default::default(),
        };
        // Act
        let messages =
            handle_control_command(&command, &mut profile, &mut runtime, &mut 0, 100).unwrap();
        // Assert
        assert_eq!(profile, before);
        assert!(!messages
            .iter()
            .any(|message| matches!(message, S2cMsg::AssistantConfigChanged { .. })));
    }
}
