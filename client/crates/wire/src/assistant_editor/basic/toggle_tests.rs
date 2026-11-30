use super::BasicToggle;
use crate::{assistant_editor::AssistantConfigEditor, AssistantConfigState};
use xlqy_core::assistant::CONFIG_SCHEMA_VERSION;

/// Every switch off; the schema default turns 生命显示 on.
fn all_off() -> AssistantConfigState {
    AssistantConfigState {
        show_life: false,
        ..Default::default()
    }
}

fn editor() -> AssistantConfigEditor {
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(CONFIG_SCHEMA_VERSION, 7, all_off());
    editor
}

#[test]
fn every_key_round_trips_to_its_toggle() {
    // Arrange
    let keys = BasicToggle::ALL.map(BasicToggle::key);

    // Act
    let parsed = keys.map(BasicToggle::from_key);

    // Assert
    assert_eq!(parsed, BasicToggle::ALL.map(Some));
    assert_eq!(BasicToggle::from_key("auto_unknown"), None);
}

#[test]
fn each_toggle_edits_only_its_own_draft_field() {
    for toggle in BasicToggle::ALL {
        // Arrange
        let mut editor = editor();

        // Act
        editor.set_basic_toggle(toggle, true);

        // Assert
        assert!(editor.basic_toggle(toggle), "{toggle:?}");
        assert!(BasicToggle::ALL
            .into_iter()
            .filter(|other| *other != toggle)
            .all(|other| !editor.basic_toggle(other)));
        assert!(editor.dirty);
        assert_eq!(editor.saved, all_off());
    }
}

#[test]
fn toggles_are_ignored_until_loaded_and_while_saving() {
    // Arrange
    let mut unloaded = AssistantConfigEditor::default();
    let mut saving = editor();
    saving.set_basic_toggle(BasicToggle::AutoTeam, true);
    saving.begin_save(3).unwrap();

    // Act
    unloaded.set_basic_toggle(BasicToggle::ShowLife, false);
    saving.set_basic_toggle(BasicToggle::ShowLife, true);

    // Assert
    assert!(unloaded.basic_toggle(BasicToggle::ShowLife));
    assert!(!unloaded.dirty);
    assert!(!saving.basic_toggle(BasicToggle::ShowLife));
    assert_eq!(saving.pending_request_id, Some(3));
}

#[test]
fn unchanged_show_life_does_not_mark_the_draft_dirty() {
    // Arrange
    let mut editor = editor();

    // Act
    editor.set_basic_toggle(BasicToggle::ShowLife, false);

    // Assert
    assert!(!editor.dirty);
}
