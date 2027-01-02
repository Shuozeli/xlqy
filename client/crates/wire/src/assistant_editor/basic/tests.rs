use crate::assistant_editor::AssistantConfigEditor;
use xlqy_core::assistant::basic::Edit;

#[test]
fn auto_team_edit_is_server_backed_and_marks_the_draft_dirty() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        7,
        Default::default(),
    );

    // Act
    editor.edit_basic(Edit::AutoTeam(true));

    // Assert
    assert!(editor.draft.auto_team);
    assert!(editor.dirty);
    assert!(!editor.saved.auto_team);
}

#[test]
fn auto_team_edit_fails_closed_until_the_server_config_is_loaded() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();

    // Act
    editor.edit_basic(Edit::AutoTeam(true));

    // Assert
    assert!(!editor.draft.auto_team);
    assert!(!editor.dirty);
}

#[test]
fn maintenance_edits_are_independent_and_server_backed() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        11,
        Default::default(),
    );

    // Act
    editor.edit_basic(Edit::AutoRepair(true));

    // Assert
    assert!(editor.draft.auto_repair);
    assert!(!editor.saved.auto_repair);
    assert!(editor.dirty);
}

#[test]
fn auto_open_edit_is_server_backed_and_independent_from_maintenance() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        13,
        Default::default(),
    );

    // Act
    editor.edit_basic(Edit::AutoOpenPackage(true));

    // Assert
    assert!(editor.draft.auto_open_package);
    assert!(!editor.draft.auto_repair);
    assert!(!editor.saved.auto_open_package);
    assert!(editor.dirty);
}

#[test]
fn auto_capture_edit_marks_only_the_capture_draft_dirty() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        13,
        Default::default(),
    );

    // Act
    editor.edit_basic(Edit::AutoCapture(true));

    // Assert
    assert!(editor.draft.auto_capture);
    assert!(!editor.saved.auto_capture);
    assert!(!editor.draft.auto_open_package);
    assert!(editor.dirty);
}

#[test]
fn auto_open_treasure_edit_marks_only_the_treasure_draft_dirty() {
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        14,
        Default::default(),
    );

    editor.edit_basic(Edit::AutoOpenTreasure(true));

    assert!(editor.draft.auto_open_treasure);
    assert!(!editor.saved.auto_open_treasure);
    assert!(!editor.draft.auto_capture);
    assert!(editor.dirty);
}
