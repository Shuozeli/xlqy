use crate::assistant_editor::AssistantConfigEditor;
use xlqy_core::assistant::{
    protection::{Color, Edit, Resource},
    CONFIG_SCHEMA_VERSION,
};

fn editor() -> AssistantConfigEditor {
    let mut value = AssistantConfigEditor::default();
    value.apply_server(CONFIG_SCHEMA_VERSION, 7, Default::default());
    value
}

fn edits() -> Vec<Edit> {
    let mut edits = vec![
        Edit::MeditationMaster(true),
        Edit::EscapeMaster(true),
        Edit::AutoMount(true),
        Edit::EfficiencyEnabled(true),
        Edit::EfficiencyInterval(-7),
    ];
    for r in [
        Resource::Life,
        Resource::Thew,
        Resource::Mana,
        Resource::PetLife,
    ] {
        edits.extend([
            Edit::MeditationEnabled(r, true),
            Edit::MeditationThreshold(r, -7),
        ]);
    }
    for c in [Color::Green, Color::Blue, Color::Purple, Color::Gold] {
        edits.push(Edit::EscapeColor(c, true));
    }
    edits
}

#[test]
fn all_controls_edit_only_the_requested_field_and_never_the_saved_configuration() {
    for edit in edits() {
        // Arrange
        let mut editor = editor();
        let saved = editor.saved.clone();
        let mut expected = saved.clone();
        match edit {
            Edit::MeditationMaster(v) => expected.meditation.enabled = v,
            Edit::EscapeMaster(v) => expected.escape.enabled = v,
            Edit::AutoMount(v) => expected.auto_mount = v,
            Edit::EfficiencyEnabled(v) => expected.efficiency.enabled = v,
            Edit::EfficiencyInterval(v) => expected.efficiency.interval_seconds = v,
            Edit::MeditationEnabled(r, v) => match r {
                Resource::Life => expected.meditation.life.enabled = v,
                Resource::Thew => expected.meditation.thew.enabled = v,
                Resource::Mana => expected.meditation.mana.enabled = v,
                Resource::PetLife => expected.meditation.pet_life.enabled = v,
            },
            Edit::MeditationThreshold(r, v) => match r {
                Resource::Life => expected.meditation.life.threshold_percent = v,
                Resource::Thew => expected.meditation.thew.threshold_percent = v,
                Resource::Mana => expected.meditation.mana.threshold_percent = v,
                Resource::PetLife => expected.meditation.pet_life.threshold_percent = v,
            },
            Edit::EscapeColor(c, v) => match c {
                Color::Green => expected.escape.green = v,
                Color::Blue => expected.escape.blue = v,
                Color::Purple => expected.escape.purple = v,
                Color::Gold => expected.escape.gold = v,
            },
        }
        // Act
        editor.edit_protection(edit);
        // Assert
        assert_eq!(editor.draft, expected, "{edit:?}");
        assert_eq!(editor.saved, saved);
        assert!(editor.can_save());
    }
}

#[test]
fn unloaded_and_conflicted_edits_cannot_mutate_or_dirty_a_draft() {
    for edit in edits() {
        for conflict in [false, true] {
            // Arrange
            let mut value = if conflict {
                editor()
            } else {
                AssistantConfigEditor::default()
            };
            value.conflict = conflict;
            let before = value.draft.clone();
            // Act
            value.edit_protection(edit);
            // Assert
            assert_eq!(value.draft, before);
            assert!(!value.dirty);
        }
    }
}

#[test]
fn unchanged_edits_preserve_pending_save_and_newer_exact_receipt_restores_on_reconnect() {
    for edit in edits() {
        // Arrange
        let mut value = editor();
        value.edit_protection(edit);
        value.begin_save(23).unwrap();
        let saved = value.draft.clone();
        // Act
        value.edit_protection(edit);
        // Assert
        assert!(value.saving);
        assert_eq!(value.pending_request_id, Some(23));
        value.apply_server(CONFIG_SCHEMA_VERSION, 8, saved.clone());
        assert!(!value.dirty);
        assert!(!value.saving);
        let mut reconnected = AssistantConfigEditor::default();
        reconnected.apply_server(CONFIG_SCHEMA_VERSION, 8, saved.clone());
        assert_eq!(reconnected.draft, saved);
    }
}
