use super::*;
use crate::assistant::AssistantConfigEditor;

fn editor() -> AssistantConfigEditor {
    let mut editor = AssistantConfigEditor::default();
    editor.initialized = true;
    editor.config_version = xlqy_core::assistant::CONFIG_SCHEMA_VERSION;
    editor
        .draft
        .activities
        .push(xlqy_wire::AssistantActivityConfigState {
            enabled: true,
            ..Default::default()
        });
    editor.saved = editor.draft.clone();
    editor
}

#[test]
fn unchanged_valid_apply_waits_for_a_real_save_before_closing() {
    // Arrange
    let mut editor = editor();
    // Act
    let result = begin_apply(&mut editor, 7);
    // Assert
    assert_eq!(result, Ok(()));
    assert!(editor.saving);
    assert!(!editor.dirty);
    assert_eq!(editor.pending_request_id, Some(7));
}

#[test]
fn changed_apply_waits_for_matching_authoritative_config() {
    // Arrange
    let mut editor = editor();
    editor.dirty = true;
    // Act
    let result = begin_apply(&mut editor, 7);
    // Assert
    assert_eq!(result, Ok(()));
    assert!(editor.saving);
    assert_eq!(editor.pending_request_id, Some(7));
}

#[test]
fn invalid_or_pending_apply_stays_visible_without_new_request() {
    for mut editor in [AssistantConfigEditor::default(), {
        let mut e = editor();
        e.saving = true;
        e
    }] {
        // Act
        let result = begin_apply(&mut editor, 7);
        // Assert
        assert!(result.is_err());
        assert_ne!(editor.pending_request_id, Some(7));
    }
}

#[test]
fn changing_session_discards_previous_accounts_draft_and_pending_save() {
    // Arrange
    let mut status = crate::assistant::AssistantServerStatus::default();
    status.synchronized = true;
    status.run_id = 42;
    status.config_editor = editor();
    status.config_editor.dirty = true;
    begin_apply(&mut status.config_editor, 7).unwrap();
    // Act
    clear_session(&mut status);
    // Assert
    assert!(!status.synchronized);
    assert_eq!(status.run_id, 0);
    assert!(!status.config_editor.initialized);
    assert!(!status.config_editor.saving);
    assert!(!status.config_editor.dirty);
    assert_eq!(status.config_editor.pending_request_id, None);
}

#[test]
fn empty_unchanged_configuration_can_be_applied_without_fake_dirty_state() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        0,
        Default::default(),
    );
    // Act
    let result = begin_apply(&mut editor, 7);
    // Assert
    assert_eq!(result, Ok(()));
    assert!(editor.saving);
    assert!(!editor.dirty);
    assert_eq!(editor.pending_request_id, Some(7));
}

#[test]
fn old_identical_snapshot_cannot_acknowledge_unchanged_apply() {
    for revision in [3, 4] {
        // Arrange
        let mut editor = AssistantConfigEditor::default();
        editor.apply_server(
            xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
            4,
            Default::default(),
        );
        begin_apply(&mut editor, 7).unwrap();
        // Act
        editor.apply_server(
            xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
            revision,
            Default::default(),
        );
        // Assert
        assert!(editor.saving);
        assert_eq!(editor.pending_request_id, Some(7));
        assert_eq!(editor.server_revision, 4);
    }
}

#[test]
fn higher_matching_revision_acknowledges_unchanged_apply() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        4,
        Default::default(),
    );
    begin_apply(&mut editor, 7).unwrap();
    // Act
    editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        5,
        Default::default(),
    );
    // Assert
    assert!(!editor.saving);
    assert!(!editor.conflict);
    assert_eq!(editor.pending_request_id, None);
    assert_eq!(editor.base_revision, 5);
}

#[test]
fn foreign_new_revision_conflicts_instead_of_acknowledging_unchanged_apply() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        4,
        Default::default(),
    );
    begin_apply(&mut editor, 7).unwrap();
    let foreign = self::editor().draft;
    // Act
    editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        5,
        foreign.clone(),
    );
    // Assert
    assert!(!editor.saving);
    assert!(editor.conflict);
    assert_eq!(editor.pending_request_id, None);
    assert_eq!(editor.saved, foreign);
    assert_eq!(editor.draft, Default::default());
}

#[test]
fn synchronized_initial_empty_configuration_can_start_without_prior_save() {
    // Arrange
    let mut status = crate::assistant::AssistantServerStatus::default();
    status.config_editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        0,
        Default::default(),
    );
    status.apply_runtime(0, 0, 0, 0, false, 0, String::new(), String::new());
    // Act
    let enabled = status.can_start();
    // Assert
    assert!(enabled);
}
