#![cfg(test)]
use crate::assistant::{handle_control_command, Runtime};
use xlqy3_shared::{
    assistant_meditation::{Config, Rule},
    models::*,
};

#[test]
fn save_meditation_while_stopped_persists_and_broadcasts_without_starting() {
    // Arrange
    let mut profile = AssistantProfile::default();
    let mut runtime = Runtime::default();
    let expected = StoredAssistantConfig {
        meditation: Config {
            enabled: true,
            life: Rule {
                enabled: true,
                threshold_percent: 137,
            },
            pet_life: Rule {
                enabled: false,
                threshold_percent: -5,
            },
            ..Default::default()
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
    assert_eq!(profile.config_revision, 1);
    assert_eq!(profile.config, expected);
    assert_eq!(runtime.phase, crate::assistant::Phase::Idle);
    assert!(messages.iter().any(|message| matches!(message,
        S2cMsg::AssistantConfigChanged {
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION, config_revision: 1, validated_config, ..
        } if validated_config == &expected)));
    let restored: AssistantProfile =
        serde_json::from_slice(&serde_json::to_vec(&profile).unwrap()).unwrap();
    assert_eq!(restored, profile);
}

#[test]
fn old_wire_version_and_stale_revision_cannot_overwrite_meditation() {
    for (version, revision) in [(4, 7), (ASSISTANT_CONFIG_SCHEMA_VERSION, 6)] {
        // Arrange
        let mut profile = AssistantProfile {
            config_revision: 7,
            ..Default::default()
        };
        profile.config.meditation.life.threshold_percent = 137;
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
