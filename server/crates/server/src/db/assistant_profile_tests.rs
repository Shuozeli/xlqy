#![cfg(test)]
use super::*;
use xlqy3_shared::models::StoredAssistantSkillSlot;

#[test]
fn assistant_v4_player_save_migrates_without_changing_medicine_or_revision() {
    // Arrange: actual old save omits the new field, not a pre-migrated profile.
    let mut player = PlayerState {
        name: "打坐迁移".into(),
        ..Default::default()
    };
    player.assistant_profile.schema_version = 4;
    player.assistant_profile.config_revision = 31;
    player.assistant_profile.config.medicine.enabled = true;
    player.assistant_profile.config.medicine.life.item_name = "小还丹".into();
    let mut expected = player.assistant_profile.clone();
    expected.schema_version = xlqy3_shared::models::ASSISTANT_CONFIG_SCHEMA_VERSION;
    let mut value = serde_json::to_value(PlayerSaveEnvelope {
        format: PLAYER_SAVE_FORMAT.into(),
        version: PLAYER_SAVE_VERSION,
        saved_at_unix_ms: 0,
        player,
    })
    .unwrap();
    value["player"]["assistant_profile"]["config"]
        .as_object_mut()
        .unwrap()
        .remove("meditation");
    value["player"]["assistant_profile"]["config"]
        .as_object_mut()
        .unwrap()
        .remove("escape");
    let serialized = serde_json::to_string(&value).unwrap();
    // Act
    let (loaded, migrated) = decode_player(&serialized).unwrap();
    // Assert
    assert!(migrated);
    assert_eq!(loaded.assistant_profile, expected);
    assert_eq!(
        loaded.assistant_profile.config.meditation,
        Default::default()
    );
    assert_eq!(loaded.assistant_profile.config.escape, Default::default());
    let current = encode_player(&loaded).unwrap();
    let (reloaded, migrated_again) = decode_player(&current).unwrap();
    assert!(!migrated_again);
    assert_eq!(reloaded.assistant_profile, expected);
}

#[test]
fn assistant_v5_meditation_and_escape_survive_production_player_writer_and_reader() {
    // Arrange
    let mut player = PlayerState {
        name: "打坐保存".into(),
        ..Default::default()
    };
    player.assistant_profile.config_revision = 32;
    let config = &mut player.assistant_profile.config.meditation;
    config.enabled = true;
    config.life.enabled = true;
    config.life.threshold_percent = 137;
    config.pet_life.threshold_percent = -5;
    player.assistant_profile.config.escape.enabled = true;
    player.assistant_profile.config.escape.blue = true;
    player.assistant_profile.config.escape.gold = true;
    player.assistant_profile.config.auto_mount = true;
    let expected = player.assistant_profile.clone();
    // Act
    let serialized = encode_player(&player).unwrap();
    let (loaded, migrated) = decode_player(&serialized).unwrap();
    // Assert
    assert!(!migrated);
    assert_eq!(loaded.assistant_profile, expected);
}

#[test]
fn assistant_fresh_characters_match_source_medicine_defaults_without_enabling_protection_rows() {
    for source_profession in 0..3 {
        for source_gender in 0..2 {
            // Arrange
            let spec = SourceCharacterCreationSpec {
                name: "新建助手角色".into(),
                source_gender,
                source_portrait: 0,
                source_profession,
                spawn_index: 0,
            };
            // Act
            let player = build_source_character(&spec).unwrap();
            // Assert
            let medicine = &player.assistant_profile.config.medicine;
            assert!(medicine.enabled);
            for rule in [
                &medicine.life,
                &medicine.thew,
                &medicine.mana,
                &medicine.pet_life,
            ] {
                assert!(!rule.enabled);
                assert_eq!(rule.threshold_percent, 50);
                assert_eq!(rule.interval_seconds, 2);
                assert!(rule.item_name.is_empty());
            }
        }
    }
}

#[test]
fn assistant_fresh_characters_start_with_combat_pickup_and_all_grades() {
    use xlqy3_shared::models::StoredAssistantActivityKind as Activity;

    // Arrange
    let spec = SourceCharacterCreationSpec {
        name: "原版助手默认".into(),
        source_gender: 0,
        source_portrait: 0,
        source_profession: 2,
        spawn_index: 0,
    };

    // Act
    let player = build_source_character(&spec).unwrap();
    let config = &player.assistant_profile.config;

    // Resource activities are opt-in for new characters.
    assert_eq!(
        config
            .activities
            .iter()
            .map(|activity| (activity.kind, activity.enabled))
            .collect::<Vec<_>>(),
        vec![
            (Activity::Combat, true),
            (Activity::Pickup, true),
            (Activity::Gather, false),
            (Activity::Mine, false),
            (Activity::Skin, false),
        ]
    );
    assert!(config.medicine.enabled);
    assert!(config.meditation.enabled);
    assert_eq!(config.escape, Default::default());
    let combat = &config.activities[0].filter;
    assert_eq!(combat.name_filter_enabled, Some(false));
    assert!(combat.excluded_monster_grades.is_empty());
    assert!(config.auto_mount);
    assert!(config.chat.enabled);
    assert!(config.auto_team);
    assert!(config.auto_open_package);
    assert!(config.auto_repair);
    assert!(config.efficiency.enabled);
    assert_eq!(config.efficiency.interval_seconds, 60);
    assert!([
        &config.meditation.life,
        &config.meditation.thew,
        &config.meditation.mana,
        &config.meditation.pet_life
    ]
    .into_iter()
    .all(|rule| rule.enabled && rule.threshold_percent == 20));

    // Assistant.cpp assigns F1-F6 at 3 seconds and F7-F10 at 30 seconds.
    assert_eq!(config.attack_skills.len(), 6);
    assert_eq!(config.support_skills.len(), 4);
    for (index, slot) in config.attack_skills.iter().enumerate() {
        assert!(!slot.disabled);
        assert_eq!(slot.quick_slot, Some(index as u8));
        assert!(slot.skill_id.is_empty());
        assert_eq!(slot.min_interval_ms, 3_000);
    }
    for (index, slot) in config.support_skills.iter().enumerate() {
        assert!(!slot.disabled);
        assert_eq!(slot.quick_slot, Some(index as u8 + 6));
        assert!(slot.skill_id.is_empty());
        assert_eq!(slot.min_interval_ms, 30_000);
    }
}

#[test]
fn assistant_v1_save_without_disabled_fields_migrates_on_decode() {
    // Arrange: actual old-format durable payload, not a pre-migrated object.
    let mut player = PlayerState {
        name: "旧助手配置".into(),
        ..Default::default()
    };
    player.assistant_profile.schema_version = 1;
    player.assistant_profile.config_revision = 9;
    player.assistant_profile.config.attack_skills = (0..6)
        .map(|i| StoredAssistantSkillSlot {
            skill_id: format!("skill-{i}"),
            min_interval_ms: 3000 + i,
            ..Default::default()
        })
        .collect();
    let expected = player.assistant_profile.config.clone();
    let mut value = serde_json::to_value(PlayerSaveEnvelope {
        format: PLAYER_SAVE_FORMAT.into(),
        version: PLAYER_SAVE_VERSION,
        saved_at_unix_ms: 0,
        player,
    })
    .unwrap();
    value["player"]["assistant_profile"]["config"]
        .as_object_mut()
        .unwrap()
        .remove("medicine");
    for slot in value["player"]["assistant_profile"]["config"]["attack_skills"]
        .as_array_mut()
        .unwrap()
    {
        slot.as_object_mut().unwrap().remove("disabled");
        slot.as_object_mut().unwrap().remove("quick_slot");
    }
    let serialized = serde_json::to_string(&value).unwrap();
    // Act
    let (loaded, migrated) = decode_player(&serialized).unwrap();
    // Assert
    assert!(migrated);
    assert_eq!(
        loaded.assistant_profile.schema_version,
        xlqy3_shared::models::ASSISTANT_CONFIG_SCHEMA_VERSION
    );
    assert_eq!(loaded.assistant_profile.config_revision, 9);
    assert_eq!(loaded.assistant_profile.config, expected);
}

#[test]
fn assistant_v2_save_preserves_disabled_and_empty_fixed_slots() {
    // Arrange
    let mut player = PlayerState {
        name: "固定助手配置".into(),
        ..Default::default()
    };
    player.assistant_profile.schema_version = 2;
    player.assistant_profile.config.attack_skills = vec![
        StoredAssistantSkillSlot {
            disabled: true,
            min_interval_ms: 7_000,
            ..Default::default()
        },
        StoredAssistantSkillSlot {
            disabled: true,
            skill_id: "停用技能".into(),
            min_interval_ms: 11_000,
            ..Default::default()
        },
        StoredAssistantSkillSlot {
            skill_id: "启用技能".into(),
            min_interval_ms: 13_000,
            ..Default::default()
        },
    ];
    let mut expected = player.assistant_profile.clone();
    expected.schema_version = xlqy3_shared::models::ASSISTANT_CONFIG_SCHEMA_VERSION;
    let serialized = serde_json::to_string(&PlayerSaveEnvelope {
        format: PLAYER_SAVE_FORMAT.into(),
        version: PLAYER_SAVE_VERSION,
        saved_at_unix_ms: 0,
        player,
    })
    .unwrap();
    // Act
    let (loaded, _) = decode_player(&serialized).unwrap();
    // Assert
    assert_eq!(loaded.assistant_profile, expected);
}

#[test]
fn assistant_v3_quick_keys_survive_player_save_and_reload() {
    // Arrange
    let mut player = PlayerState {
        name: "快捷助手配置".into(),
        ..Default::default()
    };
    player.assistant_profile.config_revision = 19;
    player.assistant_profile.schema_version = 3;
    player.assistant_profile.config.attack_skills = (0..6)
        .map(|index| StoredAssistantSkillSlot {
            quick_slot: Some(index),
            disabled: index == 2,
            min_interval_ms: 3000 + u32::from(index),
            ..Default::default()
        })
        .collect();
    player.assistant_profile.config.support_skills = (6..10)
        .map(|index| StoredAssistantSkillSlot {
            quick_slot: Some(index),
            min_interval_ms: 30_000,
            ..Default::default()
        })
        .collect();
    let mut expected = player.assistant_profile.clone();
    expected.schema_version = xlqy3_shared::models::ASSISTANT_CONFIG_SCHEMA_VERSION;
    // Construct an actual legacy save. The current writer correctly rejects v3;
    // migration belongs to the reader, not to a weakened write-side guard.
    let serialized = serde_json::to_string(&PlayerSaveEnvelope {
        format: PLAYER_SAVE_FORMAT.into(),
        version: PLAYER_SAVE_VERSION,
        saved_at_unix_ms: 0,
        player,
    })
    .unwrap();
    // Act
    let (loaded, migrated) = decode_player(&serialized).unwrap();
    // Assert
    assert!(migrated);
    assert_eq!(loaded.assistant_profile, expected);
    assert!(loaded
        .assistant_profile
        .config
        .attack_skills
        .iter()
        .chain(&loaded.assistant_profile.config.support_skills)
        .all(|slot| slot.skill_id.is_empty()));
    // Migrated records must also survive the current writer and reader.
    let current = encode_player(&loaded).unwrap();
    let (reloaded, migrated_again) = decode_player(&current).unwrap();
    assert!(!migrated_again);
    assert_eq!(reloaded.assistant_profile, expected);
}
