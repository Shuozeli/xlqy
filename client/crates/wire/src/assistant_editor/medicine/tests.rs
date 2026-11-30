use crate::assistant_editor::AssistantConfigEditor;
use xlqy_core::assistant::{
    medicine::{Resource, Rule},
    CONFIG_SCHEMA_VERSION,
};

fn editor() -> AssistantConfigEditor {
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(CONFIG_SCHEMA_VERSION, 7, Default::default());
    editor
}

#[test]
fn sequential_field_events_merge_without_clobbering_other_fields_and_preserve_editable_ranges() {
    use xlqy_core::assistant::medicine::Edit;
    // Arrange
    let mut editor = editor();
    // Act
    for edit in [
        Edit::Enabled(Resource::Life, true),
        Edit::Threshold(Resource::Life, 137),
        Edit::Interval(Resource::Life, -2),
        Edit::ItemName(Resource::Life, " 自定义符 ".into()),
        Edit::Master(true),
    ] {
        editor.edit_medicine(edit);
    }
    // Assert
    assert_eq!(
        editor.draft.medicine.life,
        Rule {
            enabled: true,
            threshold_percent: 137,
            interval_seconds: -2,
            item_name: " 自定义符 ".into()
        }
    );
    assert!(editor.draft.medicine.enabled);
    assert_eq!(editor.draft.medicine.thew, Rule::default());
    assert!(editor.can_save());
}

#[test]
fn unloaded_or_conflicted_editor_rejects_medicine_intents() {
    use xlqy_core::assistant::medicine::Edit;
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
        editor.edit_medicine(Edit::Master(true));
        // Assert
        assert_eq!(editor.draft, before);
        assert!(!editor.dirty);
    }
}

#[test]
fn each_medicine_row_edit_preserves_other_rows_and_inactive_settings() {
    for resource in [
        Resource::Life,
        Resource::Thew,
        Resource::Mana,
        Resource::PetLife,
    ] {
        // Arrange
        let mut editor = editor();
        let rule = Rule {
            enabled: false,
            threshold_percent: 37,
            interval_seconds: 0,
            item_name: "小还丹".into(),
        };
        let mut expected = editor.draft.clone();
        *expected.medicine.rule_mut(resource) = rule.clone();
        // Act
        editor.set_medicine_rule(resource, rule);
        // Assert
        assert_eq!(editor.draft, expected);
        assert!(!editor.draft.medicine.enabled);
        assert!(editor.dirty);
        assert!(editor.can_save());
    }
}

#[test]
fn unchanged_rule_does_not_cancel_a_pending_save() {
    // Arrange
    let mut editor = editor();
    editor.begin_save(29).unwrap();
    // Act
    editor.set_medicine_rule(Resource::Life, Rule::default());
    editor.set_medicine_enabled(false);
    // Assert
    assert!(editor.saving);
    assert_eq!(editor.pending_request_id, Some(29));
}

#[test]
fn toggling_master_back_does_not_leave_a_spurious_dirty_draft() {
    // Arrange
    let mut editor = editor();
    editor.set_medicine_enabled(true);
    // Act
    editor.set_medicine_enabled(false);
    // Assert
    assert_eq!(editor.draft, editor.saved);
    assert!(!editor.dirty);
}

#[test]
fn save_confirmation_includes_medicine_and_does_not_accept_an_old_snapshot() {
    // Arrange
    let mut editor = editor();
    editor.set_medicine_enabled(true);
    editor.set_medicine_rule(
        Resource::Life,
        Rule {
            enabled: true,
            item_name: "小还丹".into(),
            ..Default::default()
        },
    );
    let expected = editor.draft.clone();
    editor.begin_save(3).unwrap();
    // Act / Assert: an old snapshot is not a matching save receipt.
    editor.apply_server(CONFIG_SCHEMA_VERSION, 7, expected.clone());
    assert!(editor.saving);
    editor.apply_server(CONFIG_SCHEMA_VERSION, 8, expected.clone());
    assert_eq!(editor.saved, expected);
    assert_eq!(editor.base_revision, 8);
    assert!(!editor.saving);
    assert!(!editor.dirty);
}

#[test]
fn foreign_change_to_medicine_alone_is_a_real_conflict_not_a_save_receipt() {
    // Arrange
    let mut editor = editor();
    editor.set_medicine_enabled(true);
    let draft = editor.draft.clone();
    editor.begin_save(7).unwrap();
    let mut foreign = draft.clone();
    foreign.medicine.life.item_name = "大还丹".into();
    // Act
    editor.apply_server(CONFIG_SCHEMA_VERSION, 8, foreign);
    // Assert
    assert!(editor.conflict);
    assert_eq!(editor.draft, draft);
    assert!(!editor.can_save());
}
