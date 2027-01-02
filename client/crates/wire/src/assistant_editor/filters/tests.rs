use crate::assistant_editor::AssistantConfigEditor;
use crate::{AssistantActivityConfigState, AssistantConfigState};
use xlqy_core::assistant::{
    filters::{Command, Edit, Kind},
    CONFIG_SCHEMA_VERSION,
};

fn editor() -> AssistantConfigEditor {
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(
        CONFIG_SCHEMA_VERSION,
        31,
        AssistantConfigState {
            activities: (0..=4)
                .map(|kind| AssistantActivityConfigState {
                    kind,
                    enabled: kind == 1,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        },
    );
    editor
}

#[test]
fn each_memo_preserves_order_blanks_duplicates_commas_and_does_not_enable_activity() {
    for kind in Kind::ALL {
        // Arrange
        let mut editor = editor();
        let before = editor.draft.clone();
        // Act
        editor.edit_filters(Command::Edit(Edit::Lines(
            kind,
            "甲,乙\r\n\r\n甲,乙\n 空格 \n".into(),
        )));
        // Assert
        let view = editor.filter_view();
        assert_eq!(
            view.config.get(kind).lines,
            ["甲,乙", "", "甲,乙", " 空格 ", ""]
        );
        assert!(!view.config.get(kind).enabled);
        assert!(editor.dirty);
        assert_eq!(editor.saved, before);
        for (old, new) in before.activities.iter().zip(&editor.draft.activities) {
            assert_eq!(old.enabled, new.enabled);
            if old.kind != kind.activity() {
                assert_eq!(old, new);
            }
        }
    }
}

#[test]
fn independent_switch_preserves_text_and_enabled_empty_memo_can_be_saved() {
    for kind in Kind::ALL {
        for lines in ["", "甲\n\n甲"] {
            // Arrange
            let mut editor = editor();
            editor.edit_filters(Command::Edit(Edit::Lines(kind, lines.into())));
            let before = editor.filter_view().config.get(kind).lines.clone();
            // Act
            editor.edit_filters(Command::Edit(Edit::Enabled(kind, true)));
            // Assert
            assert!(editor.filter_view().config.get(kind).enabled);
            assert_eq!(editor.filter_view().config.get(kind).lines, before);
            assert!(editor.can_save());
        }
    }
}

#[test]
fn edits_and_discards_are_rejected_while_unloaded_saving_conflicted_or_wrong_version() {
    for boundary in 0..4 {
        // Arrange
        let mut editor = editor();
        editor.draft.activities[4].filter.boss_policy = 2;
        match boundary {
            0 => editor.initialized = false,
            1 => editor.saving = true,
            2 => editor.conflict = true,
            _ => editor.config_version = 6,
        }
        let before = editor.clone();
        // Act
        editor.edit_filters(Command::Edit(Edit::Enabled(Kind::Combat, true)));
        editor.edit_filters(Command::DiscardLegacy { activity: 4 });
        // Assert
        assert_eq!(editor, before);
    }
}

#[test]
fn unsupported_rules_are_visible_and_explicit_discard_is_group_local_and_revertible() {
    // Arrange
    let mut editor = editor();
    let mut config = editor.draft.clone();
    config.activities[4].filter.exclude_exact_names = vec!["旧怪物".into()];
    config.activities[4]
        .filter
        .preferences
        .push(crate::AssistantTargetPreferenceState {
            exact_name: "旧优先".into(),
            priority: 8,
            ..Default::default()
        });
    config.activities[1].filter.include_exact_names = vec!["旧剥取".into()];
    editor.apply_server(CONFIG_SCHEMA_VERSION, 32, config.clone());
    let view = editor.filter_view();
    assert_eq!(view.legacy.len(), 2);
    assert!(view
        .legacy
        .iter()
        .flat_map(|g| &g.details)
        .any(|text| text.contains("旧怪物")));
    assert!(view
        .legacy
        .iter()
        .flat_map(|g| &g.details)
        .any(|text| text.contains("旧优先")));
    // Act
    editor.edit_filters(Command::DiscardLegacy { activity: 4 });
    // Assert
    assert_eq!(editor.saved, config);
    assert_eq!(editor.filter_view().legacy.len(), 1);
    assert_eq!(editor.draft.activities[1], config.activities[1]);
    assert!(editor.dirty);
    assert_eq!(
        editor.draft.activities[4].filter.name_filter_enabled,
        Some(false)
    );
    editor.revert();
    assert_eq!(editor.draft, config);
}

#[test]
fn legacy_state_cannot_be_overwritten_by_normal_edit_or_unknown_discard() {
    // Arrange
    let mut editor = editor();
    editor.draft.activities[4].filter.include_template_ids = vec!["old-id".into()];
    let before = editor.clone();
    // Act
    for command in [
        Command::Edit(Edit::Lines(Kind::Combat, "新怪物".into())),
        Command::DiscardLegacy { activity: 5 },
        Command::DiscardLegacy { activity: 0 },
    ] {
        editor.edit_filters(command);
    }
    // Assert
    assert_eq!(editor, before);
    assert!(editor.validation_error().unwrap().contains("旧过滤规则"));
}

#[test]
fn saved_acknowledged_source_lines_remain_exact_after_reload() {
    // Arrange
    let mut editor = editor();
    editor.edit_filters(Command::Edit(Edit::Lines(Kind::Mine, "甲\n\n甲\n".into())));
    editor.edit_filters(Command::Edit(Edit::Enabled(Kind::Mine, true)));
    let submitted = editor.draft.clone();
    editor.begin_save(8).unwrap();
    // Act
    editor.apply_server(CONFIG_SCHEMA_VERSION, 32, submitted.clone());
    editor.revert();
    // Assert
    assert_eq!(editor.draft, submitted);
    assert_eq!(editor.saved, submitted);
    assert!(!editor.dirty);
    assert!(!editor.saving);
    assert_eq!(editor.filter_view().config.mine.lines, ["甲", "", "甲", ""]);
}

#[test]
fn malformed_memo_does_not_modify_data_and_idempotent_edits_do_not_mark_dirty() {
    for text in ["甲\0乙", "甲\r乙", ""] {
        // Arrange
        let mut editor = editor();
        let before = editor.draft.clone();
        // Act
        editor.edit_filters(Command::Edit(Edit::Lines(Kind::Mine, text.into())));
        // Assert
        assert_eq!(editor.draft, before);
        assert!(!editor.dirty);
    }
}

#[test]
fn monster_grades_are_saved_with_the_combat_rule_and_are_not_a_legacy_rule() {
    // Arrange
    let mut editor = editor();
    // Act: only green and blue
    for grade in [5, 1, 4] {
        editor.edit_filters(Command::Edit(Edit::AttackGrade(grade, false)));
    }
    // Assert
    let combat = editor.draft.activities.iter().find(|a| a.kind == 4).unwrap();
    assert_eq!(combat.filter.excluded_monster_grades, [1, 4, 5]);
    assert_eq!(combat.filter.name_filter_enabled, Some(false));
    let view = editor.filter_view();
    assert!(view.legacy.is_empty());
    assert!(view.config.attacks_grade(2) && view.config.attacks_grade(3));
}

#[test]
fn changing_names_keeps_the_monster_grades() {
    // Arrange
    let mut editor = editor();
    editor.edit_filters(Command::Edit(Edit::AttackGrade(1, false)));
    // Act
    editor.edit_filters(Command::Edit(Edit::Lines(Kind::Combat, "山鸡".into())));
    // Assert
    let combat = editor.draft.activities.iter().find(|a| a.kind == 4).unwrap();
    assert_eq!(combat.filter.excluded_monster_grades, [1]);
}

#[test]
fn an_unknown_monster_grade_changes_nothing() {
    // Arrange
    let mut editor = editor();
    // Act
    for grade in [0, 6] {
        editor.edit_filters(Command::Edit(Edit::AttackGrade(grade, false)));
    }
    // Assert
    assert!(!editor.dirty);
}

#[test]
fn every_grade_subset_round_trips_and_select_all_only_edits_the_draft() {
    for mask in 0..32 {
        let mut editor = editor();
        editor.set_activity_enabled(4, true);
        editor.edit_filters(Command::Edit(Edit::Enabled(Kind::Combat, true)));
        editor.edit_filters(Command::Edit(Edit::Lines(Kind::Combat, "狼\n\n狼".into())));
        for grade in 1..=5 {
            editor.edit_filters(Command::Edit(Edit::AttackGrade(grade, mask & (1 << (grade - 1)) != 0)));
        }
        let submitted = editor.draft.clone();
        editor.begin_save(8).unwrap();
        editor.apply_server(CONFIG_SCHEMA_VERSION, 32, submitted.clone());
        editor.revert();
        let view = editor.filter_view();
        assert!(view.combat_enabled);
        assert_eq!(view.config.attacks_no_grade(), mask == 0);
        for grade in 1..=5 {
            assert_eq!(view.config.attacks_grade(grade), mask & (1 << (grade - 1)) != 0);
        }
        editor.edit_filters(Command::Edit(Edit::AllGrades));
        let restored = editor.filter_view();
        assert!(restored.config.excluded_grades.is_empty());
        assert_eq!(restored.config.combat, view.config.combat);
        assert_eq!(editor.saved, submitted);
        assert_eq!(editor.dirty, mask != 31);
    }
}
