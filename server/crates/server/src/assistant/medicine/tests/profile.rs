#![cfg(test)]
use crate::assistant::{handle_control_command, Runtime};
use xlqy3_shared::{
    assistant_medicine::{Config, Rule},
    models::*,
};

#[test]
fn saving_medicine_while_stopped_updates_durable_profile_and_broadcasts_exact_fields() {
    // Arrange
    let mut profile = AssistantProfile::default();
    let mut runtime = Runtime::default();
    let expected = StoredAssistantConfig {
        medicine: Config {
            enabled: true,
            mana: Rule {
                enabled: true,
                threshold_percent: 31,
                interval_seconds: 3,
                item_name: "法力药".into(),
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
    assert!(messages
        .iter()
        .any(|message| matches!(message, S2cMsg::AssistantConfigChanged {
        config_version: ASSISTANT_CONFIG_SCHEMA_VERSION, config_revision: 1, validated_config, ..
    } if validated_config == &expected)));
    let restored: AssistantProfile =
        serde_json::from_slice(&serde_json::to_vec(&profile).unwrap()).unwrap();
    assert_eq!(restored, profile);
}

#[test]
fn old_wire_version_and_stale_revision_cannot_overwrite_medicine() {
    for (version, revision) in [(4, 7), (ASSISTANT_CONFIG_SCHEMA_VERSION, 6)] {
        // Arrange
        let mut profile = AssistantProfile {
            config_revision: 7,
            ..Default::default()
        };
        profile.config.medicine.life.item_name = "保留的药名".into();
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
