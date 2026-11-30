use crate::assistant_editor::AssistantConfigEditor;
use xlqy_core::assistant::{
    meditation::{Config, Rule},
    CONFIG_SCHEMA_VERSION,
};

fn editor() -> AssistantConfigEditor {
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(CONFIG_SCHEMA_VERSION, 7, Default::default());
    editor
}

fn config() -> Config {
    Config {
        enabled: true,
        life: Rule {
            enabled: true,
            threshold_percent: 137,
        },
        pet_life: Rule {
            enabled: false,
            threshold_percent: -5,
        },
        ..Default::default()
    }
}

#[test]
fn local_draft_keeps_signed_values_without_changing_saved_settings_or_medicine() {
    // Arrange
    let mut editor = editor();
    let saved = editor.saved.clone();
    // Act
    editor.set_meditation(config());
    // Assert
    assert_eq!(editor.draft.meditation, config());
    assert_eq!(editor.saved, saved);
    assert_eq!(editor.draft.medicine, saved.medicine);
    assert!(editor.can_save());
}

#[test]
fn unloaded_or_conflicted_editor_rejects_edits() {
    for conflict in [false, true] {
        // Arrange
        let mut editor = if conflict {
            editor()
        } else {
            AssistantConfigEditor::default()
        };
        editor.conflict = conflict;
        let before = editor.draft.clone();
        // Act
        editor.set_meditation(config());
        // Assert
        assert_eq!(editor.draft, before);
        assert!(!editor.dirty);
    }
}

#[test]
fn unchanged_edit_does_not_cancel_pending_save() {
    // Arrange
    let mut editor = editor();
    editor.begin_save(29).unwrap();
    // Act
    editor.set_meditation(Default::default());
    // Assert
    assert!(editor.saving);
    assert_eq!(editor.pending_request_id, Some(29));
}

#[test]
fn old_snapshot_cannot_acknowledge_new_meditation_save() {
    // Arrange
    let mut editor = editor();
    editor.set_meditation(config());
    editor.begin_save(3).unwrap();
    let draft = editor.draft.clone();
    // Act
    editor.apply_server(CONFIG_SCHEMA_VERSION, 7, draft.clone());
    // Assert
    assert!(editor.saving);
    assert_ne!(editor.saved, draft);
}

#[test]
fn matching_newer_broadcast_acknowledges_and_reconnect_restores_exact_meditation() {
    // Arrange
    let mut editor = editor();
    editor.set_meditation(config());
    editor.begin_save(3).unwrap();
    let draft = editor.draft.clone();
    // Act
    editor.apply_server(CONFIG_SCHEMA_VERSION, 8, draft.clone());
    // Assert
    assert_eq!(editor.saved, draft);
    assert_eq!(editor.base_revision, 8);
    assert!(!editor.saving);
    assert!(!editor.dirty);
    let mut reconnected = AssistantConfigEditor::default();
    reconnected.apply_server(CONFIG_SCHEMA_VERSION, 8, editor.saved.clone());
    assert_eq!(reconnected.draft, draft);
    assert!(!reconnected.dirty);
}

#[test]
fn meditation_only_foreign_change_is_conflict_not_save_receipt() {
    // Arrange
    let mut editor = editor();
    editor.set_meditation(config());
    editor.begin_save(3).unwrap();
    let draft = editor.draft.clone();
    let mut foreign = draft.clone();
    foreign.meditation.thew.threshold_percent = 41;
    // Act
    editor.apply_server(CONFIG_SCHEMA_VERSION, 8, foreign);
    // Assert
    assert!(editor.conflict);
    assert_eq!(editor.draft, draft);
    assert!(!editor.can_save());
}
