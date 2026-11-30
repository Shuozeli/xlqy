use super::*;

#[test]
fn filter_commands_are_forwarded_as_typed_editor_actions() {
    for command in [
        Command::Edit(Edit::Enabled(Kind::Mine, true)),
        Command::DiscardLegacy { activity: 4 },
    ] {
        // Arrange
        let mut model = crate::UiModel::default();
        // Act
        let actions = crate::reduce(
            &mut model,
            crate::UiEvent::AssistantFilters(command.clone()),
        );
        // Assert
        assert_eq!(
            actions,
            vec![crate::ServerAction::AssistantFilters(command)]
        );
    }
    for kind in Kind::ALL {
        assert_eq!(Kind::from_activity(kind.activity()), Some(kind));
    }
}

#[test]
fn disabled_filter_ignores_a_retained_nonempty_memo() {
    // Arrange
    let filter = NameFilter {
        enabled: false,
        lines: vec!["莲花".into()],
    };
    // Act
    let allowed = filter.allows("二级药草");
    // Assert
    assert!(allowed);
}

#[test]
fn enabled_empty_memo_denies_every_target_including_empty_names() {
    // Arrange
    let filter = NameFilter {
        enabled: true,
        lines: vec![],
    };
    // Act
    let results = ["莲花", "强盗", ""].map(|name| filter.allows(name));
    // Assert
    assert_eq!(results, [false; 3]);
}

#[test]
fn blank_lines_cannot_match_an_empty_display_name() {
    // Arrange
    let filter = NameFilter {
        enabled: true,
        lines: vec![String::new()],
    };
    // Act
    let allowed = filter.allows("");
    // Assert
    assert!(!allowed);
}

#[test]
fn comparison_is_exact_not_substring_casefold_trim_or_comma_split() {
    // Arrange
    let filter = NameFilter {
        enabled: true,
        lines: vec![
            "莲花".into(),
            "Boss".into(),
            "甲,乙".into(),
            " 铜矿 ".into(),
        ],
    };
    // Act
    let results = [
        "莲花",
        "二级莲花",
        "莲花 ",
        "boss",
        "Boss",
        "甲",
        "乙",
        "甲,乙",
        "铜矿",
        " 铜矿 ",
    ]
    .map(|name| filter.allows(name));
    // Assert
    assert_eq!(
        results,
        [true, false, false, false, true, false, false, true, false, true]
    );
}

#[test]
fn memo_edits_preserve_order_duplicates_blanks_spaces_and_commas_for_each_group() {
    for kind in Kind::ALL {
        // Arrange
        let mut config = Config::default();
        // Act
        let changed = config.apply(Edit::Lines(
            kind,
            "莲花\r\n\r\n莲花\r\n 铜矿，银矿 \r\n".into(),
        ));
        // Assert
        assert_eq!(changed, Ok(true));
        assert_eq!(
            config.get(kind).lines,
            ["莲花", "", "莲花", " 铜矿，银矿 ", ""]
        );
        assert!(!config.get(kind).enabled, "editing Memo must not enable it");
        for other in Kind::ALL.into_iter().filter(|other| *other != kind) {
            assert_eq!(config.get(other), &NameFilter::default());
        }
    }
}

#[test]
fn enabling_each_group_retains_its_memo_without_changing_other_groups() {
    for kind in Kind::ALL {
        // Arrange
        let mut config = Config::default();
        config.apply(Edit::Lines(kind, "莲花".into())).unwrap();
        // Act
        let changed = config.apply(Edit::Enabled(kind, true));
        // Assert
        assert_eq!(changed, Ok(true));
        assert_eq!(
            config.get(kind),
            &NameFilter {
                enabled: true,
                lines: vec!["莲花".into()]
            }
        );
        for other in Kind::ALL.into_iter().filter(|other| *other != kind) {
            assert_eq!(config.get(other), &NameFilter::default());
        }
    }
}

#[test]
fn clearing_a_memo_retains_the_enabled_switch_and_therefore_denies_all() {
    // Arrange
    let mut config = Config::default();
    config.gather = NameFilter {
        enabled: true,
        lines: vec!["莲花".into()],
    };
    // Act
    let changed = config.apply(Edit::Lines(Kind::Gather, String::new()));
    let allowed = config.gather.allows("莲花");
    // Assert
    assert_eq!(changed, Ok(true));
    assert!(config.gather.enabled);
    assert!(config.gather.lines.is_empty());
    assert!(!allowed);
}

#[test]
fn invalid_control_characters_do_not_partially_replace_a_draft() {
    for text in ["新名字\0", "新名字\r旧名字"] {
        // Arrange
        let mut config = Config::default();
        config.mine.lines = vec!["铜矿".into()];
        let before = config.clone();
        // Act
        let result = config.apply(Edit::Lines(Kind::Mine, text.into()));
        // Assert
        assert_eq!(result, Err(EditError::UnsupportedControlCharacter));
        assert_eq!(config, before);
    }
}

#[test]
fn idempotent_edits_do_not_report_changes() {
    // Arrange
    let mut config = Config::default();
    // Act
    let enabled = config.apply(Edit::Enabled(Kind::Pickup, false));
    let lines = config.apply(Edit::Lines(Kind::Pickup, String::new()));
    // Assert
    assert_eq!((enabled, lines), (Ok(false), Ok(false)));
}

#[test]
fn source_has_no_skinning_filter_or_unknown_activity_alias() {
    // Arrange
    let codes = [0, 1, 2, 3, 4, 5, 255];
    // Act
    let kinds = codes.map(Kind::from_activity);
    // Assert
    assert_eq!(
        kinds,
        [
            Some(Kind::Pickup),
            None,
            Some(Kind::Gather),
            Some(Kind::Mine),
            Some(Kind::Combat),
            None,
            None
        ]
    );
}
