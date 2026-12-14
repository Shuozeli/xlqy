use crate::assistant::{migrate_profile, Config, ConfigError};
use xlqy3_shared::models::{
    AssistantProfile, StoredAssistantActivityConfig as Activity,
    StoredAssistantActivityKind as Kind, StoredAssistantBossPolicy as Boss,
    StoredAssistantTargetFilter as Filter, ASSISTANT_CONFIG_SCHEMA_VERSION,
};

const KINDS: [Kind; 4] = [Kind::Pickup, Kind::Combat, Kind::Gather, Kind::Mine];

fn profile(kind: Kind, enabled: Option<bool>, lines: &[&str]) -> AssistantProfile {
    AssistantProfile {
        config_revision: 31,
        config: xlqy3_shared::models::StoredAssistantConfig {
            activities: vec![Activity {
                kind,
                enabled: true,
                filter: Filter {
                    name_filter_enabled: enabled,
                    include_exact_names: lines.iter().map(|s| s.to_string()).collect(),
                    ..Default::default()
                },
            }],
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn each_kind_converts_independent_switch_and_retained_memo_to_runtime() {
    for kind in KINDS {
        for enabled in [false, true] {
            // Arrange
            let profile = profile(kind, Some(enabled), &["矿石", "", "矿石", " A,B "]);
            // Act
            let runtime = Config::try_from(&profile.config).unwrap();
            // Assert
            let filter = &runtime.activities[0].filter;
            assert_eq!(filter.name_filter_enabled, Some(enabled));
            assert_eq!(filter.include_exact_names, ["矿石", "", "矿石", " A,B "]);
            for (name, matched) in [
                ("矿石", true),
                ("矿石碎片", false),
                ("", false),
                ("A,B", false),
                (" A,B ", true),
                (" A,b ", false),
            ] {
                assert_eq!(
                    super::allows(
                        filter.name_filter_enabled,
                        &filter.include_exact_names,
                        name
                    ),
                    !enabled || matched
                );
            }
        }
    }
}

#[test]
fn enabled_empty_and_only_blank_lists_deny_all() {
    for lines in [vec![], vec!["".into(), "".into()]] {
        // Arrange
        let enabled = Some(true);
        // Act
        let actual: Vec<_> = ["矿石", ""]
            .iter()
            .map(|name| super::allows(enabled, &lines, name))
            .collect();
        // Assert
        assert_eq!(actual, [false, false]);
    }
}

#[test]
fn v1_through_v6_migrate_only_equivalent_lists_preserving_revision_order_and_activity() {
    for version in 1..=6 {
        for kind in KINDS {
            for names in [vec![], vec!["矿石", "矿石", " A,B "]] {
                // Arrange
                let mut profile = profile(kind, None, &names);
                profile.schema_version = version;
                profile.config.activities[0].enabled = false;
                let before = profile.config.clone();
                // Act
                let changed = migrate_profile(&mut profile).unwrap();
                // Assert
                assert!(changed);
                assert_eq!(profile.schema_version, ASSISTANT_CONFIG_SCHEMA_VERSION);
                assert_eq!(profile.config_revision, 31);
                assert!(!profile.config.activities[0].enabled);
                assert_eq!(
                    profile.config.activities[0].filter.include_exact_names,
                    before.activities[0].filter.include_exact_names
                );
                assert_eq!(
                    profile.config.activities[0].filter.name_filter_enabled,
                    Some(!names.is_empty())
                );
                assert!(Config::try_from(&profile.config).is_ok());
                assert!(!migrate_profile(&mut profile).unwrap());
            }
        }
    }
}

#[test]
fn unsupported_legacy_filters_are_retained_and_reported_not_silently_executed() {
    let mut variants = vec![Filter::default(); 8];
    variants[0].exclude_exact_names.push("旧排除".into());
    variants[1].include_template_ids.push("old/id".into());
    variants[2].exclude_template_ids.push("old/id".into());
    variants[3]
        .excluded_monster_grades
        .push(xlqy3_shared::models::MonsterGrade::Gold);
    variants[4].boss_policy = Boss::OnlyBosses;
    variants[5].preferences.push(Default::default());
    variants[6].include_exact_names.push("".into());
    variants[7].include_exact_names.push("🦊".into());
    for filter in variants {
        // Arrange
        let mut profile = profile(Kind::Combat, None, &[]);
        profile.schema_version = 6;
        profile.config.activities[0].filter = filter;
        let before = profile.config.clone();
        // Act
        let changed = migrate_profile(&mut profile).unwrap();
        // Assert
        assert!(changed);
        assert_eq!(profile.config, before);
        assert_eq!(
            Config::try_from(&profile.config),
            Err(ConfigError::LegacyTargetFilter)
        );
    }
}

#[test]
fn skin_has_no_source_switch_and_legacy_skin_rules_are_never_guessed() {
    // Arrange
    let mut legacy = profile(Kind::Skin, None, &["狼"]);
    legacy.schema_version = 6;
    let before = legacy.config.clone();
    // Act
    migrate_profile(&mut legacy).unwrap();
    // Assert
    assert_eq!(legacy.config, before);
    assert_eq!(
        Config::try_from(&legacy.config),
        Err(ConfigError::LegacyTargetFilter)
    );
    for enabled in [false, true] {
        let source = profile(Kind::Skin, Some(enabled), &[]);
        assert_eq!(
            Config::try_from(&source.config),
            Err(ConfigError::InvalidNameFilter)
        );
    }
}

#[test]
fn invalid_source_and_version_smuggling_fail_without_partial_migration() {
    for (version, kind, name) in [
        (6, Kind::Mine, "矿石"),
        (7, Kind::Skin, ""),
        (7, Kind::Mine, "甲\n乙"),
        (7, Kind::Mine, "\r"),
        (7, Kind::Mine, "\0"),
        (7, Kind::Mine, "🦊"),
    ] {
        // Arrange
        let mut profile = profile(kind, Some(false), &[name]);
        profile.schema_version = version;
        profile.config.activities.insert(0, Activity::default());
        let before = profile.clone();
        // Act
        let result = migrate_profile(&mut profile);
        // Assert
        assert!(result.is_err());
        assert_eq!(profile, before);
    }
}

#[test]
fn source_switch_cannot_hide_advanced_legacy_rules_even_when_disabled() {
    for enabled in [false, true] {
        // Arrange
        let mut profile = profile(Kind::Combat, Some(enabled), &["狼"]);
        profile.config.activities[0].filter.boss_policy = Boss::OnlyBosses;
        // Act
        let result = Config::try_from(&profile.config);
        // Assert
        assert_eq!(result, Err(ConfigError::InvalidNameFilter));
    }
}

#[test]
fn monster_grades_run_beside_either_state_of_the_name_switch() {
    use xlqy3_shared::models::MonsterGrade::{Gold, White};
    for enabled in [Some(false), Some(true)] {
        // Arrange
        let mut profile = profile(Kind::Combat, enabled, &["山鸡"]);
        profile.config.activities[0].filter.excluded_monster_grades = vec![White, Gold];
        // Act
        let config = Config::try_from(&profile.config);
        // Assert
        assert_eq!(config.unwrap().activities[0].filter.excluded_monster_grades, [1, 5]);
    }
}

#[test]
fn monster_grades_are_refused_for_resources_repeats_and_unknown_grades() {
    use xlqy3_shared::models::MonsterGrade::{Gold, Unspecified};
    for (kind, grades) in [
        (Kind::Gather, vec![Gold]),
        (Kind::Combat, vec![Gold, Gold]),
        (Kind::Combat, vec![Unspecified]),
    ] {
        // Arrange
        let mut profile = profile(kind, Some(false), &[]);
        profile.config.activities[0].filter.excluded_monster_grades = grades;
        // Act
        let config = Config::try_from(&profile.config);
        // Assert
        assert_eq!(config, Err(ConfigError::InvalidNameFilter));
    }
}
