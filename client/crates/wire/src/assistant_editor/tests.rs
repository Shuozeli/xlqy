use super::*;
use crate::{AssistantActivityConfigState, AssistantConfigState};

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
fn filter_popup_is_transactional_and_empty_means_all() {
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 1, config());
    editor.open_filter_popup(ACTIVITY_PICKUP);
    editor.filter_popup.as_mut().unwrap().include_names_input = "药草，矿石".into();
    editor.cancel_filter_popup();
    assert_eq!(editor.filter_summary(ACTIVITY_PICKUP), "全部目标");
    editor.open_filter_popup(ACTIVITY_PICKUP);
    editor.filter_popup.as_mut().unwrap().exclude_names_input = "破损木剑".into();
    editor.apply_filter_popup();
    assert_eq!(editor.filter_summary(ACTIVITY_PICKUP), "排除 1 项");
}

#[test]
fn skill_slot_defaults_and_existing_ordered_list_edits_are_preserved() {
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 1, config());
    for index in 0..4 {
        editor.set_skill_slot(
            false,
            index,
            Some(xlqy_core::AssistantQuickSlot::ALL[index]),
        );
        editor.set_skill_slot(
            true,
            index,
            Some(xlqy_core::AssistantQuickSlot::ALL[index + 6]),
        );
    }
    assert_eq!(editor.draft.attack_skills.len(), 4);
    assert_eq!(editor.draft.support_skills.len(), 4);
    assert!(editor
        .draft
        .attack_skills
        .iter()
        .all(|slot| slot.min_interval_ms == 3_000));
    assert!(editor
        .draft
        .support_skills
        .iter()
        .all(|slot| slot.min_interval_ms == 30_000));
    editor.set_skill_interval_seconds(true, 1, 45);
    assert_eq!(editor.draft.support_skills[1].min_interval_ms, 45_000);
    editor.set_skill_slot(false, 1, None);
    assert!(editor.draft.attack_skills[1].skill_id.is_empty());
    assert!(editor.draft.attack_skills[1].disabled);
    assert_eq!(editor.draft.attack_skills[2].quick_slot, Some(2));
}

#[test]
fn first_server_config_of_a_session_yields_its_life_display_once() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    let mut stored = config();
    stored.show_life = false;
    editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 7, stored);
    let mut later = config();
    later.show_life = true;
    editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 8, later);

    // Act
    let first = editor.take_session_life_display();
    let second = editor.take_session_life_display();

    // Assert
    assert_eq!(first, Some(false));
    assert_eq!(second, None);
}

#[test]
fn pull_sync_discards_local_draft_clears_conflict_and_adopts_server_truth() {
    // Arrange: client has dirty draft + conflict from an older revision.
    let mut editor = AssistantConfigEditor::default();
    let initial = config();
    editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 3, initial);
    let _ = editor.take_session_life_display();
    editor.edit_basic(xlqy_core::assistant::basic::Edit::AutoTeam(true));
    assert!(editor.dirty);
    editor.conflict = true;

    // Act: user opens Assistant -> begin_sync locks editing and discards local draft;
    // authoritative snapshot arrives from the server.
    editor.begin_sync();
    assert!(editor.syncing);
    assert!(!editor.editable());
    assert!(!editor.dirty);
    assert!(!editor.conflict);

    let mut latest = config();
    latest.auto_capture = true;
    latest.show_life = false;
    editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 9, latest.clone());

    // Assert: server truth replaces both saved & draft and re-syncs show_life.
    assert!(!editor.syncing);
    assert!(editor.editable());
    assert!(!editor.dirty);
    assert!(!editor.conflict);
    assert_eq!(editor.server_revision, 9);
    assert_eq!(editor.base_revision, 9);
    assert_eq!(editor.saved, latest);
    assert_eq!(editor.draft, latest);
    assert_eq!(editor.take_session_life_display(), Some(false));
}

#[test]
fn edits_on_every_page_are_ignored_while_a_save_awaits_confirmation() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 7, config());
    editor.edit_basic(xlqy_core::assistant::basic::Edit::AutoRepair(true));
    editor.begin_save(41).unwrap();
    let in_flight = editor.draft.clone();

    // Act
    editor.edit_basic(xlqy_core::assistant::basic::Edit::AutoTeam(true));
    editor.set_activity_enabled(ACTIVITY_PICKUP, false);
    editor.edit_protection(xlqy_core::assistant::protection::Edit::AutoMount(true));
    editor.edit_medicine(xlqy_core::assistant::medicine::Edit::Master(true));
    editor.set_medicine_enabled(true);
    let mut meditation = editor.draft.meditation.clone();
    meditation.enabled = !meditation.enabled;
    editor.set_meditation(meditation);
    editor.set_skill_slot(true, 0, Some(xlqy_core::AssistantQuickSlot::ALL[6]));
    editor.set_skill_interval_seconds(true, 0, 45);
    editor.open_filter_popup(ACTIVITY_PICKUP);
    editor.filter_popup.as_mut().unwrap().exclude_names_input = "破损木剑".into();
    editor.apply_filter_popup();

    // Assert
    assert!(!editor.editable());
    assert_eq!(editor.draft, in_flight);
    assert!(editor.saving);
    assert_eq!(editor.pending_request_id, Some(41));
}

#[test]
fn the_pending_save_is_still_acknowledged_after_ignored_edits() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 7, config());
    editor.edit_basic(xlqy_core::assistant::basic::Edit::AutoRepair(true));
    editor.begin_save(41).unwrap();
    let in_flight = editor.draft.clone();
    editor.edit_protection(xlqy_core::assistant::protection::Edit::AutoMount(true));
    editor.set_activity_enabled(ACTIVITY_COMBAT, false);

    // Act
    editor.apply_server(xlqy_core::assistant::CONFIG_SCHEMA_VERSION, 8, in_flight);

    // Assert
    assert!(!editor.conflict);
    assert!(!editor.saving);
    assert!(!editor.dirty);
    assert_eq!(editor.base_revision, 8);
    assert!(editor.feedback.contains("已保存为配置版本 8"));
}
