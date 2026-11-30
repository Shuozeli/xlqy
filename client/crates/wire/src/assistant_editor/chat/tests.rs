use crate::assistant_editor::AssistantConfigEditor;
use xlqy_core::assistant::{chat::Edit, CONFIG_SCHEMA_VERSION};

fn editor() -> AssistantConfigEditor {
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(CONFIG_SCHEMA_VERSION, 3, Default::default());
    editor
}

#[test]
fn memo_preserves_blank_duplicate_and_trailing_lines() {
    // Arrange
    let mut editor = editor();
    // Act
    editor.edit_chat(Edit::Lines("甲\r\n\r\n甲\n".into()));
    // Assert
    assert_eq!(editor.draft.chat.lines, ["甲", "", "甲", ""]);
    assert!(editor.dirty);
    assert!(editor.saved.chat.lines.is_empty());
}

#[test]
fn in_flight_save_cannot_be_overwritten_by_a_late_memo_edit() {
    // Arrange
    let mut editor = editor();
    editor.begin_save(7).unwrap();
    // Act
    editor.edit_chat(Edit::Lines("迟到".into()));
    // Assert
    assert!(editor.draft.chat.lines.is_empty());
    assert!(editor.saving);
}

#[test]
fn acknowledged_saved_lines_survive_config_broadcast_and_reload() {
    // Arrange
    let mut editor = editor();
    editor.edit_chat(Edit::Lines("甲\n乙".into()));
    let submitted = editor.draft.clone();
    editor.begin_save(7).unwrap();
    // Act
    editor.apply_server(CONFIG_SCHEMA_VERSION, 4, submitted.clone());
    // Assert
    assert_eq!(editor.saved, submitted);
    assert_eq!(editor.draft, submitted);
    assert!(!editor.dirty);
    assert!(!editor.saving);
}

#[test]
fn private_channel_does_not_mutate_source_five_channel_selection() {
    // Arrange
    let mut editor = editor();
    // Act
    editor.edit_chat(Edit::Channel(5));
    // Assert
    assert_eq!(editor.draft.chat.channel, 0);
    assert!(!editor.dirty);
}
