use crate::assistant_editor::{skill_slot_count, AssistantConfigEditor};
use crate::{AssistantActivityConfigState, AssistantConfigState, AssistantSkillSlotState};
use xlqy_core::AssistantQuickSlot;

fn config(attacks: usize, support: usize) -> AssistantConfigState {
    let slots = |count, start| {
        (0..count)
            .map(|index| AssistantSkillSlotState {
                quick_slot: Some(start + index as u8),
                min_interval_ms: 1_000 + index as u32 * 1_000,
                ..Default::default()
            })
            .collect()
    };
    AssistantConfigState {
        chat: Default::default(),
        medicine: Default::default(),
        meditation: Default::default(),
        escape: Default::default(),
        auto_mount: false,
        auto_team: false,
        auto_repair: false,
        auto_open_package: false,
        efficiency: Default::default(),
        show_life: true,
        auto_capture: false,
        auto_open_treasure: false,
        activities: vec![AssistantActivityConfigState {
            kind: 4,
            enabled: true,
            ..Default::default()
        }],
        attack_skills: slots(attacks, 0),
        support_skills: slots(support, 6),
    }
}

#[test]
fn source_slot_capacity_is_six_and_four() {
    // Arrange / Act
    let limits = (skill_slot_count(false), skill_slot_count(true));
    // Assert
    assert_eq!(limits, (6, 4));
}

#[test]
fn source_support_only_configuration_is_valid_without_auto_attack() {
    // Arrange
    let mut configured = config(0, 1);
    configured.activities.clear();
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 1, configured);
    // Act
    let result = editor.validation_error();
    // Assert
    assert_eq!(result, None);
}

#[test]
fn disabled_support_is_valid_when_all_world_activities_are_off() {
    // Arrange
    let mut configured = config(0, 1);
    configured.activities.clear();
    configured.support_skills[0].disabled = true;
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 1, configured);
    // Act
    let result = editor.validation_error();
    // Assert
    assert_eq!(result, None);
}

#[test]
fn source_fifth_and_sixth_attack_slots_can_be_added() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 1, config(4, 4));
    // Act
    editor.set_skill_slot(false, 4, Some(AssistantQuickSlot::ALL[4]));
    editor.set_skill_slot(false, 5, Some(AssistantQuickSlot::ALL[5]));
    // Assert
    assert_eq!(editor.draft.attack_skills.len(), 6);
    assert_eq!(editor.draft.attack_skills[4].quick_slot, Some(4));
    assert_eq!(editor.draft.attack_skills[5].quick_slot, Some(5));
    assert_eq!(editor.draft.attack_skills[5].min_interval_ms, 3_000);
    assert!(editor.can_save());
}

#[test]
fn source_slot_overflow_does_not_mutate_valid_configuration() {
    for (support, index) in [(false, 6), (true, 4)] {
        // Arrange
        let mut editor = AssistantConfigEditor::default();
        editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 1, config(6, 4));
        let before = editor.draft.clone();
        // Act
        editor.set_skill_slot(support, index, Some(AssistantQuickSlot::ALL[0]));
        // Assert
        assert_eq!(editor.draft, before);
        assert!(!editor.dirty);
    }
}

#[test]
fn source_slot_validation_rejects_each_overflow_and_accepts_short_lists() {
    for (attacks, support, valid) in [(6, 4, true), (4, 4, true), (7, 4, false), (6, 5, false)] {
        // Arrange
        let mut editor = AssistantConfigEditor::default();
        editor.apply_server(
            xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
            1,
            config(attacks, support),
        );
        // Act
        let error = editor.validation_error();
        // Assert
        assert_eq!(error.is_none(), valid);
    }
}

#[test]
fn source_six_slot_configuration_reloads_without_truncation() {
    // Arrange: model a fresh editor receiving the authoritative saved config.
    let expected = config(6, 4);
    let mut editor = AssistantConfigEditor::default();
    // Act
    editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        12,
        expected.clone(),
    );
    // Assert
    assert_eq!(editor.saved, expected);
    assert_eq!(editor.draft, expected);
    assert_eq!(editor.base_revision, 12);
    assert_eq!(editor.validation_error(), None);
}

#[test]
fn fixed_sixth_slot_can_be_selected_before_any_other_slot() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 1, config(0, 0));
    // Act
    editor.set_skill_slot(false, 5, Some(AssistantQuickSlot::ALL[5]));
    // Assert
    assert_eq!(editor.draft.attack_skills.len(), 6);
    assert!(editor.draft.attack_skills[..5]
        .iter()
        .all(|s| s.disabled && s.skill_id.is_empty()));
    assert_eq!(editor.draft.attack_skills[5].quick_slot, Some(5));
    assert!(!editor.draft.attack_skills[5].disabled);
    assert!(editor.can_save());
}

#[test]
fn clearing_a_fixed_slot_does_not_shift_or_change_neighbors() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 1, config(6, 4));
    let original = editor.draft.clone();
    // Act
    editor.set_skill_slot(false, 1, None);
    // Assert
    let mut expected = original;
    expected.attack_skills[1].skill_id.clear();
    expected.attack_skills[1].quick_slot = None;
    expected.attack_skills[1].disabled = true;
    assert_eq!(editor.draft, expected);
    assert!(editor.can_save());
}

#[test]
fn toggling_a_slot_retains_its_skill_interval_and_position() {
    for support in [false, true] {
        // Arrange
        let mut editor = AssistantConfigEditor::default();
        editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 1, config(6, 4));
        let mut expected = editor.draft.clone();
        if support {
            expected.support_skills[1].disabled = true;
        } else {
            expected.attack_skills[1].disabled = true;
        }
        // Act
        editor.toggle_skill_slot(support, 1);
        // Assert
        assert_eq!(editor.draft, expected);
        assert!(editor.can_save());
    }
}

#[test]
fn legacy_or_unknown_server_cannot_accept_disabled_slot_semantics() {
    for version in [
        1,
        2,
        3,
        4,
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION + 1,
        99,
    ] {
        // Arrange
        let mut editor = AssistantConfigEditor::default();
        editor.apply_server(version, 1, config(6, 4));
        // Act
        editor.toggle_skill_slot(false, 0);
        // Assert
        assert!(!editor.can_save());
        assert!(editor.validation_error().is_some());
    }
}

#[test]
fn legacy_id_is_preserved_until_explicit_key_selection_then_cleared() {
    // Arrange
    let mut configured = config(1, 0);
    configured.attack_skills[0].quick_slot = None;
    configured.attack_skills[0].skill_id = "old-fixed-id".into();
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        7,
        configured.clone(),
    );
    assert!(editor.validation_error().unwrap().contains("重新选择"));
    assert!(!editor.saved_bindings_ready());
    // Act
    editor.set_skill_slot(false, 0, Some(AssistantQuickSlot::ALL[9]));
    // Assert
    assert_eq!(editor.saved, configured); // no local edit mutates the saved copy
    assert!(!editor.saved_bindings_ready());
    assert!(editor.draft.attack_skills[0].skill_id.is_empty());
    assert_eq!(editor.draft.attack_skills[0].quick_slot, Some(9));
    assert_eq!(editor.draft.attack_skills[0].min_interval_ms, 1_000);
    assert!(editor.can_save());
}
