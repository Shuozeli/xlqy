use crate::assistant_editor::AssistantConfigEditor;
use xlqy_core::{assistant::AssistantSkillEdit as Edit, AssistantQuickSlot};

fn editor() -> AssistantConfigEditor {
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        1,
        Default::default(),
    );
    editor
}

#[test]
fn source_skill_select_does_not_enable_unchecked_missing_row() {
    // Arrange
    let mut editor = editor();
    // Act
    editor.edit_skill(Edit::Select {
        support: false,
        index: 0,
        key: AssistantQuickSlot::ALL[9],
    });
    // Assert
    let slot = &editor.draft.attack_skills[0];
    assert_eq!(slot.quick_slot, Some(9));
    assert!(slot.disabled);
    assert_eq!(slot.min_interval_ms, 3000);
    assert!(editor.dirty);
}

#[test]
fn source_skill_checkbox_can_enable_a_new_last_support_row() {
    // Arrange
    let mut editor = editor();
    // Act
    editor.edit_skill(Edit::Enabled {
        support: true,
        index: 3,
        enabled: true,
    });
    // Assert
    assert_eq!(editor.draft.support_skills.len(), 4);
    assert!(editor.draft.support_skills[..3].iter().all(|s| s.disabled));
    let slot = &editor.draft.support_skills[3];
    assert_eq!(slot.quick_slot, Some(9));
    assert!(!slot.disabled);
    assert_eq!(slot.min_interval_ms, 30000);
}

#[test]
fn source_skill_interval_accepts_custom_seconds_without_enabling_row() {
    // Arrange
    let mut editor = editor();
    // Act
    editor.edit_skill(Edit::Interval {
        support: false,
        index: 5,
        seconds: 17,
    });
    // Assert
    assert_eq!(editor.draft.attack_skills[5].min_interval_ms, 17000);
    assert!(editor.draft.attack_skills.iter().all(|s| s.disabled));
}

#[test]
fn source_skill_edit_rejects_unready_saving_conflict_and_invalid_rows() {
    for condition in 0..5 {
        // Arrange
        let mut editor = editor();
        match condition {
            0 => editor.initialized = false,
            1 => editor.saving = true,
            2 => editor.conflict = true,
            _ => {}
        }
        let before = editor.draft.clone();
        let (support, index) = match condition {
            3 => (false, 6),
            4 => (true, 4),
            _ => (false, 0),
        };
        // Act
        editor.edit_skill(Edit::Enabled {
            support,
            index,
            enabled: true,
        });
        // Assert
        assert_eq!(editor.draft, before);
        assert!(!editor.dirty);
    }
}

#[test]
fn source_skill_event_is_forwarded_without_mutating_ui_model() {
    // Arrange
    let mut model = xlqy_core::UiModel::default();
    let edit = Edit::Enabled {
        support: false,
        index: 0,
        enabled: true,
    };
    // Act
    let actions = xlqy_core::reduce(&mut model, xlqy_core::UiEvent::AssistantSkill(edit));
    // Assert
    assert_eq!(actions, vec![xlqy_core::ServerAction::AssistantSkill(edit)]);
}
