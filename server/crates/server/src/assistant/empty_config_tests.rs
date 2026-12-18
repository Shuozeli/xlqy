use super::*;

fn empty() -> Config {
    Config { activities: vec![], attack_skills: vec![], support_skills: vec![] }
}

#[test]
fn empty_source_configuration_starts_without_inventing_an_activity() {
    // Arrange
    let mut runtime = Runtime::default();
    // Act
    let result = runtime.start(7, 0, empty());
    // Assert
    assert!(result.is_ok());
    assert_eq!(runtime.phase, Phase::Searching);
    assert_eq!(runtime.config, Some(empty()));
}

#[test]
fn all_disabled_source_activities_fall_through_to_random_move_not_combat() {
    // Arrange
    let mut configured = empty();
    configured.activities = vec![activity(ActivityKind::Combat), activity(ActivityKind::Gather)];
    for activity in &mut configured.activities { activity.enabled = false; }
    let mut runtime = running(configured);
    let targets = [target("enemy", "强盗", TargetCapability::Enemy, 1_010)];
    // Act
    let intents = runtime.tick(1, &player(), &targets, &[skill("fire", 100)]);
    // Assert
    assert!(matches!(intents.as_slice(), [Intent::NavigateToRoam { .. }]));
    assert!(runtime.target.is_none());
    assert!(runtime.pending_action_id.is_none());
}

#[test]
fn empty_profile_can_be_saved_with_an_authoritative_revision_and_reply() {
    // Arrange
    let mut profile = AssistantProfile::default();
    let mut runtime = Runtime::default();
    let mut next_run = 0;
    let command = C2sMsg::AssistantUpdateConfig {
        client_request_id: 7, run_id: 0, expected_runtime_revision: 0,
        expected_config_revision: 0, config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
        config: StoredAssistantConfig::default(),
    };
    // Act
    let replies = handle_control_command(&command, &mut profile, &mut runtime, &mut next_run, 100).unwrap();
    // Assert
    assert_eq!(profile.config_revision, 1);
    assert_eq!(profile.config, StoredAssistantConfig::default());
    assert!(matches!(replies.as_slice(), [
        S2cMsg::AssistantControlResult { kind: AssistantControlResultKind::Accepted, .. },
        S2cMsg::AssistantConfigChanged { config_revision: 1, validated_config, .. }
    ] if validated_config == &StoredAssistantConfig::default()));
}

#[test]
fn initial_empty_profile_can_start_at_revision_zero() {
    // Arrange
    let mut profile = AssistantProfile::default();
    let mut runtime = Runtime::default();
    let mut next_run = 0;
    // Act
    let replies = handle_control_command(&C2sMsg::AssistantStart {
        client_request_id: 7, expected_runtime_revision: 0, expected_config_revision: 0,
    }, &mut profile, &mut runtime, &mut next_run, 100).unwrap();
    // Assert
    assert!(matches!(replies.first(), Some(S2cMsg::AssistantControlResult {
        kind: AssistantControlResultKind::Accepted, ..
    })));
    assert_eq!(runtime.phase, Phase::Searching);
}

#[test]
fn empty_configuration_does_not_bypass_stale_revision_protection() {
    // Arrange
    let mut profile = AssistantProfile::default();
    profile.config_revision = 4;
    let before = profile.clone();
    let mut runtime = Runtime::default();
    let mut next_run = 0;
    // Act
    let replies = handle_control_command(&C2sMsg::AssistantUpdateConfig {
        client_request_id: 7, run_id: 0, expected_runtime_revision: 0,
        expected_config_revision: 3, config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
        config: StoredAssistantConfig::default(),
    }, &mut profile, &mut runtime, &mut next_run, 100).unwrap();
    // Assert
    assert_eq!(profile, before);
    assert!(matches!(
        replies.as_slice(),
        [
            S2cMsg::AssistantControlResult {
                kind: AssistantControlResultKind::StaleRevision,
                ..
            },
            S2cMsg::AssistantSnapshot {
                config_revision: 4,
                ..
            },
        ]
    ));
}
