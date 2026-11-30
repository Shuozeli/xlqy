#![cfg(test)]
use super::*;
use xlqy3_shared::assistant_escape::Config;

#[test]
fn legacy_versions_cannot_enable_new_auto_mount_field() {
    for version in 1..=4 {
        // Arrange
        let mut profile = AssistantProfile {
            schema_version: version,
            ..Default::default()
        };
        profile.config.auto_mount = true;
        let before = profile.clone();
        // Act
        let result = migrate_profile(&mut profile);
        // Assert
        assert!(result.is_err());
        assert_eq!(profile, before);
    }
}

#[test]
fn legacy_versions_cannot_smuggle_any_escape_checkbox_even_with_master_disabled() {
    for version in 1..=4 {
        for bits in 1u8..32 {
            // Arrange
            let mut profile = AssistantProfile {
                schema_version: version,
                ..Default::default()
            };
            profile.config.escape = Config {
                enabled: bits & 1 != 0,
                green: bits & 2 != 0,
                blue: bits & 4 != 0,
                purple: bits & 8 != 0,
                gold: bits & 16 != 0,
            };
            let before = profile.clone();
            // Act
            let result = migrate_profile(&mut profile);
            // Assert
            assert!(result.is_err(), "version={version} bits={bits}");
            assert_eq!(profile, before);
        }
    }
}

#[test]
fn current_version_retains_all_escape_combinations_and_revision() {
    for bits in 0u8..32 {
        // Arrange
        let mut profile = AssistantProfile {
            config_revision: 93,
            ..Default::default()
        };
        profile.config.escape = Config {
            enabled: bits & 1 != 0,
            green: bits & 2 != 0,
            blue: bits & 4 != 0,
            purple: bits & 8 != 0,
            gold: bits & 16 != 0,
        };
        let before = profile.clone();
        // Act
        let changed = migrate_profile(&mut profile).unwrap();
        // Assert
        assert!(!changed);
        assert_eq!(profile, before);
    }
}

#[test]
fn durable_escape_declaration_rejects_unknown_fields_and_wrong_types() {
    for input in [
        r#"{"enabled":true,"gren":true}"#,
        r#"{"enabled":true,"gold":1}"#,
    ] {
        // Arrange
        let declaration = input;
        // Act
        let result = serde_json::from_str::<Config>(declaration);
        // Assert
        assert!(result.is_err());
    }
}
