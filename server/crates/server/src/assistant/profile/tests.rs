#![cfg(test)]
use super::*;
use xlqy3_shared::models::StoredAssistantSkillSlot;

#[test]
fn legacy_migration_preserves_every_slot_and_revision() {
    // Arrange
    let mut profile = AssistantProfile {
        schema_version: 1,
        config_revision: 9,
        ..Default::default()
    };
    profile.config.attack_skills = (0..6)
        .map(|i| StoredAssistantSkillSlot {
            skill_id: format!("skill-{i}"),
            min_interval_ms: 3000 + i,
            ..Default::default()
        })
        .collect();
    let original = profile.config.clone();
    // Act
    let migrated = migrate_profile(&mut profile).unwrap();
    // Assert
    assert!(migrated);
    assert_eq!(profile.schema_version, ASSISTANT_CONFIG_SCHEMA_VERSION);
    assert_eq!(profile.config_revision, 9);
    assert_eq!(profile.config, original);
}

#[test]
fn current_profile_is_idempotent_and_unknown_versions_fail_unchanged() {
    for version in [
        0,
        ASSISTANT_CONFIG_SCHEMA_VERSION,
        ASSISTANT_CONFIG_SCHEMA_VERSION + 1,
        99,
    ] {
        // Arrange
        let mut profile = AssistantProfile {
            schema_version: version,
            ..Default::default()
        };
        let original = profile.clone();
        // Act
        let result = migrate_profile(&mut profile);
        // Assert
        assert_eq!(profile, original);
        if version == ASSISTANT_CONFIG_SCHEMA_VERSION {
            assert!(!result.unwrap());
        } else {
            assert!(result.is_err());
        }
    }
}

#[test]
fn legacy_disabled_or_empty_entries_are_not_silently_migrated() {
    for disabled in [false, true] {
        // Arrange
        let mut profile = AssistantProfile {
            schema_version: 1,
            ..Default::default()
        };
        profile.config.attack_skills.push(StoredAssistantSkillSlot {
            disabled,
            skill_id: if disabled {
                "skill".into()
            } else {
                String::new()
            },
            ..Default::default()
        });
        let original = profile.clone();
        // Act
        let result = migrate_profile(&mut profile);
        // Assert
        assert!(result.is_err());
        assert_eq!(profile, original);
    }
}

#[test]
fn v2_ids_are_preserved_but_not_executable_until_explicit_rebinding() {
    // Arrange
    let mut profile = AssistantProfile {
        schema_version: 2,
        config_revision: 7,
        ..Default::default()
    };
    profile.config.attack_skills.push(StoredAssistantSkillSlot {
        skill_id: "old-fixed-id".into(),
        min_interval_ms: 1234,
        disabled: true,
        ..Default::default()
    });
    let original = profile.config.clone();
    // Act
    let changed = migrate_profile(&mut profile).unwrap();
    // Assert
    assert!(changed);
    assert_eq!(profile.schema_version, ASSISTANT_CONFIG_SCHEMA_VERSION);
    assert_eq!(profile.config_revision, 7);
    assert_eq!(profile.config, original);
    assert_eq!(
        crate::assistant::Config::try_from(&profile.config),
        Err(crate::assistant::ConfigError::LegacySkillBinding)
    );
}

#[test]
fn malformed_or_mixed_key_declarations_fail_without_mutation() {
    for (version, quick_slot, legacy) in [(2, Some(0), ""), (3, Some(10), ""), (3, Some(0), "old")]
    {
        // Arrange
        let mut profile = AssistantProfile {
            schema_version: version,
            ..Default::default()
        };
        profile.config.attack_skills.push(StoredAssistantSkillSlot {
            quick_slot,
            skill_id: legacy.into(),
            ..Default::default()
        });
        let original = profile.clone();
        // Act
        let result = migrate_profile(&mut profile);
        // Assert
        assert!(result.is_err());
        assert_eq!(profile, original);
    }
}

#[test]
fn v3_migration_preserves_keys_and_revision_and_keeps_new_protection_off() {
    // Arrange: actual old durable shape omits medicine entirely.
    let mut profile: AssistantProfile = serde_json::from_str(
        r#"{
        "schema_version":3,"config_revision":27,"config":{
            "activities":[],"attack_skills":[],"support_skills":[]
        }}"#,
    )
    .unwrap();
    profile.config.attack_skills.push(StoredAssistantSkillSlot {
        quick_slot: Some(9),
        min_interval_ms: 3210,
        ..Default::default()
    });
    let before = profile.config.clone();
    // Act
    let migrated = migrate_profile(&mut profile).unwrap();
    // Assert
    assert!(migrated);
    assert_eq!(profile.schema_version, ASSISTANT_CONFIG_SCHEMA_VERSION);
    assert_eq!(profile.config_revision, 27);
    assert_eq!(profile.config, before);
    assert!(!profile.config.medicine.enabled);
    assert!(!profile.config.medicine.life.enabled);
}

#[test]
fn legacy_version_cannot_smuggle_new_medicine_settings_into_migration() {
    for version in 1..=3 {
        // Arrange
        let mut profile = AssistantProfile {
            schema_version: version,
            ..Default::default()
        };
        profile.config.medicine.life.item_name = "未经支持的旧配置".into();
        let before = profile.clone();
        // Act
        let result = migrate_profile(&mut profile);
        // Assert
        assert!(result.is_err());
        assert_eq!(profile, before);
    }
}

#[test]
fn v7_migration_defaults_auto_team_off_and_rejects_backported_enablement() {
    // Arrange: v7 predates the independently persisted source AutoJoinTeam flag.
    let mut legacy = AssistantProfile {
        schema_version: 7,
        config_revision: 31,
        ..Default::default()
    };

    // Act
    let changed = migrate_profile(&mut legacy).unwrap();

    // Assert
    assert!(changed);
    assert_eq!(legacy.schema_version, ASSISTANT_CONFIG_SCHEMA_VERSION);
    assert_eq!(legacy.config_revision, 31);
    assert!(!legacy.config.auto_team);

    // Arrange: claiming the new field under the old schema is ambiguous.
    let mut smuggled = AssistantProfile {
        schema_version: 7,
        ..Default::default()
    };
    smuggled.config.auto_team = true;
    let before = smuggled.clone();

    // Act
    let result = migrate_profile(&mut smuggled);

    // Assert
    assert!(result.is_err());
    assert_eq!(smuggled, before);
}

#[test]
fn v8_migration_defaults_maintenance_off_and_rejects_backported_enablement() {
    // Arrange: v8 predates the independently persisted source maintenance flags.
    let mut legacy = AssistantProfile {
        schema_version: 8,
        config_revision: 41,
        ..Default::default()
    };

    // Act
    let changed = migrate_profile(&mut legacy).unwrap();

    // Assert
    assert!(changed);
    assert_eq!(legacy.schema_version, ASSISTANT_CONFIG_SCHEMA_VERSION);
    assert_eq!(legacy.config_revision, 41);
    assert!(!legacy.config.auto_repair);
    assert!(!legacy.config.auto_identify);

    for edit in [(true, false), (false, true)] {
        // Arrange: claiming a v9 field under v8 is ambiguous.
        let mut smuggled = AssistantProfile {
            schema_version: 8,
            ..Default::default()
        };
        smuggled.config.auto_repair = edit.0;
        smuggled.config.auto_identify = edit.1;
        let before = smuggled.clone();

        // Act
        let result = migrate_profile(&mut smuggled);

        // Assert
        assert!(result.is_err());
        assert_eq!(smuggled, before);
    }
}

#[test]
fn v9_migration_defaults_auto_open_off_and_rejects_backported_enablement() {
    // Arrange: v9 predates the independently persisted source AutoOpenItem flag.
    let mut legacy = AssistantProfile {
        schema_version: 9,
        config_revision: 47,
        ..Default::default()
    };

    // Act
    let changed = migrate_profile(&mut legacy).unwrap();

    // Assert
    assert!(changed);
    assert_eq!(legacy.schema_version, ASSISTANT_CONFIG_SCHEMA_VERSION);
    assert_eq!(legacy.config_revision, 47);
    assert!(!legacy.config.auto_open_package);

    // Arrange: claiming the v10 field under v9 is ambiguous.
    let mut smuggled = AssistantProfile {
        schema_version: 9,
        ..Default::default()
    };
    smuggled.config.auto_open_package = true;
    let before = smuggled.clone();

    // Act
    let result = migrate_profile(&mut smuggled);

    // Assert
    assert!(result.is_err());
    assert_eq!(smuggled, before);
}

#[test]
fn v10_migration_defaults_efficiency_off_at_sixty_and_rejects_backported_changes() {
    // Arrange: v10 predates source AutoRandom efficiency protection.
    let mut legacy = AssistantProfile {
        schema_version: 10,
        config_revision: 53,
        ..Default::default()
    };

    // Act
    let changed = migrate_profile(&mut legacy).unwrap();

    // Assert
    assert!(changed);
    assert_eq!(legacy.schema_version, ASSISTANT_CONFIG_SCHEMA_VERSION);
    assert_eq!(legacy.config_revision, 53);
    assert!(!legacy.config.efficiency.enabled);
    assert_eq!(legacy.config.efficiency.interval_seconds, 60);

    for (enabled, interval_seconds) in [(true, 60), (false, 30)] {
        // Arrange: either v11 field changed under v10 is ambiguous.
        let mut smuggled = AssistantProfile {
            schema_version: 10,
            ..Default::default()
        };
        smuggled.config.efficiency.enabled = enabled;
        smuggled.config.efficiency.interval_seconds = interval_seconds;
        let before = smuggled.clone();

        // Act
        let result = migrate_profile(&mut smuggled);

        // Assert
        assert!(result.is_err());
        assert_eq!(smuggled, before);
    }
}

#[test]
fn v11_json_without_life_display_migrates_to_the_observed_on_default() {
    // Arrange: v11 durable storage predates the source 生命显示 key.
    let mut legacy: AssistantProfile = serde_json::from_str(
        r#"{"schema_version":11,"config_revision":61,"config":{
            "activities":[],"attack_skills":[],"support_skills":[]
        }}"#,
    )
    .unwrap();

    // Act
    let changed = migrate_profile(&mut legacy).unwrap();

    // Assert
    assert!(changed);
    assert_eq!(legacy.schema_version, ASSISTANT_CONFIG_SCHEMA_VERSION);
    assert_eq!(legacy.config_revision, 61);
    assert!(legacy.config.show_life);
}

#[test]
fn legacy_version_cannot_declare_life_display_off() {
    // Arrange: a v12 field written under v11 is ambiguous.
    let mut smuggled = AssistantProfile {
        schema_version: 11,
        ..Default::default()
    };
    smuggled.config.show_life = false;
    let before = smuggled.clone();

    // Act
    let result = migrate_profile(&mut smuggled);

    // Assert
    assert!(result.is_err());
    assert_eq!(smuggled, before);
}

#[test]
fn current_profile_persists_life_display_off_through_storage_json() {
    // Arrange
    let mut profile = AssistantProfile::default();
    profile.config.show_life = false;
    let stored = serde_json::to_string(&profile).unwrap();

    // Act
    let restored: AssistantProfile = serde_json::from_str(&stored).unwrap();

    // Assert
    assert_eq!(restored.schema_version, ASSISTANT_CONFIG_SCHEMA_VERSION);
    assert!(!restored.config.show_life);
}

#[test]
fn v12_json_without_auto_capture_migrates_with_capture_off() {
    // Arrange: v12 durable storage predates the remake 自动捕捉 key.
    let mut legacy: AssistantProfile = serde_json::from_str(
        r#"{"schema_version":12,"config_revision":7,"config":{
            "activities":[],"attack_skills":[],"support_skills":[],"show_life":false
        }}"#,
    )
    .unwrap();

    // Act
    let changed = migrate_profile(&mut legacy).unwrap();

    // Assert
    assert!(changed);
    assert_eq!(legacy.schema_version, ASSISTANT_CONFIG_SCHEMA_VERSION);
    assert_eq!(legacy.config_revision, 7);
    assert!(!legacy.config.auto_capture);
    assert!(!legacy.config.show_life);
}

#[test]
fn legacy_version_cannot_declare_auto_capture() {
    // Arrange: a v13 field written under v12 is ambiguous.
    let mut smuggled = AssistantProfile {
        schema_version: 12,
        ..Default::default()
    };
    smuggled.config.auto_capture = true;
    let before = smuggled.clone();

    // Act
    let result = migrate_profile(&mut smuggled);

    // Assert
    assert!(result.is_err());
    assert_eq!(smuggled, before);
}

#[test]
fn current_profile_persists_auto_capture_through_storage_json() {
    // Arrange
    let mut profile = AssistantProfile::default();
    profile.config.auto_capture = true;
    let stored = serde_json::to_string(&profile).unwrap();

    // Act
    let restored: AssistantProfile = serde_json::from_str(&stored).unwrap();

    // Assert
    assert_eq!(restored.schema_version, ASSISTANT_CONFIG_SCHEMA_VERSION);
    assert!(restored.config.auto_capture);
}
