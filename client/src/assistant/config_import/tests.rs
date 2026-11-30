use super::import_file;
use xlqy_wire::{
    assistant_editor::{AssistantConfigEditor, ACTIVITY_ORDER},
    AssistantActivityConfigState, AssistantConfigState,
};

fn config() -> AssistantConfigState {
    AssistantConfigState {
        activities: ACTIVITY_ORDER
            .iter()
            .map(|(kind, _)| AssistantActivityConfigState {
                kind: *kind,
                enabled: true,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn imported_file_is_saved_immediately_without_apply() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 7, config());
    let mut imported = config();
    imported.auto_team = true;

    // Act
    import_file(&mut editor, imported.clone(), 31).unwrap();

    // Assert
    assert_eq!(editor.draft, imported);
    assert!(editor.saving);
    assert_eq!(editor.pending_request_id, Some(31));
    assert_eq!(editor.base_revision, 7);
    assert!(editor.feedback.contains("立即生效"));
}

#[test]
fn imported_file_replaces_a_conflicted_draft_on_the_newest_revision() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 7, config());
    editor.edit_basic(xlqy_core::assistant::basic::Edit::AutoTeam(true));
    editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 9, config());
    assert!(editor.conflict);

    // Act
    import_file(&mut editor, config(), 32).unwrap();

    // Assert
    assert!(!editor.conflict);
    assert_eq!(editor.base_revision, 9);
    assert_eq!(editor.pending_request_id, Some(32));
}

#[test]
fn unsavable_imported_file_leaves_the_editor_unchanged() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 7, config());
    let before = editor.clone();
    let mut imported = config();
    imported.attack_skills = vec![xlqy_wire::AssistantSkillSlotState {
        quick_slot: Some(12),
        ..Default::default()
    }];

    // Act
    let result = import_file(&mut editor, imported, 33);

    // Assert
    assert!(result.is_err());
    assert_eq!(editor, before);
}
