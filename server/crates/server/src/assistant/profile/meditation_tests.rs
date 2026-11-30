#![cfg(test)]
use super::*;

#[test]
fn v4_migration_preserves_medicine_and_revision_without_enabling_meditation() {
    // Arrange
    let mut profile: AssistantProfile = serde_json::from_str(
        r#"{
        "schema_version":4,"config_revision":19,"config":{
            "activities":[],"attack_skills":[],"support_skills":[],
            "medicine":{"enabled":true,"mana":{"enabled":true,
                "threshold_percent":37,"interval_seconds":2,"item_name":"法力药"}}
        }}"#,
    )
    .unwrap();
    let before = profile.config.clone();
    // Act
    let changed = migrate_profile(&mut profile).unwrap();
    // Assert
    assert!(changed);
    assert_eq!(profile.schema_version, ASSISTANT_CONFIG_SCHEMA_VERSION);
    assert_eq!(profile.config_revision, 19);
    assert_eq!(profile.config, before);
    assert_eq!(profile.config.meditation, Default::default());
}

#[test]
fn older_versions_cannot_smuggle_new_meditation_configuration() {
    for version in 1..=4 {
        // Arrange
        let mut profile = AssistantProfile {
            schema_version: version,
            ..Default::default()
        };
        profile.config.meditation.life.threshold_percent = 137;
        let before = profile.clone();
        // Act
        let result = migrate_profile(&mut profile);
        // Assert
        assert!(result.is_err());
        assert_eq!(profile, before);
    }
}

#[test]
fn current_meditation_config_is_preserved_without_migration() {
    // Arrange
    let mut profile = AssistantProfile::default();
    profile.config.meditation.enabled = true;
    profile.config.meditation.pet_life.threshold_percent = -5;
    let before = profile.clone();
    // Act
    let changed = migrate_profile(&mut profile).unwrap();
    // Assert
    assert!(!changed);
    assert_eq!(profile, before);
}
