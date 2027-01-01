use super::*;
use xlqy3_shared::models::{StoredAssistantActivityConfig, StoredAssistantTargetFilter};

fn listing(enabled: bool, names: &[&str]) -> StoredAssistantConfig {
    StoredAssistantConfig {
        activities: vec![StoredAssistantActivityConfig {
            kind: StoredAssistantActivityKind::Combat,
            enabled: true,
            filter: StoredAssistantTargetFilter {
                name_filter_enabled: Some(enabled),
                include_exact_names: names.iter().map(|name| (*name).to_owned()).collect(),
                ..Default::default()
            },
        }],
        ..Default::default()
    }
}

fn lines(config: &StoredAssistantConfig) -> Vec<String> {
    unknown_name_lines(config, ["百华仙子", "凌波仙子", "神犬"].into_iter())
}

#[test]
fn a_name_with_one_wrong_character_is_named_with_the_right_one() {
    // Arrange
    let config = listing(true, &["白华仙子", "凌波仙子", ""]);

    // Act
    let lines = lines(&config);

    // Assert
    assert_eq!(lines, ["仙侣助手：打怪过滤里的「白华仙子」没有这种怪，是不是「百华仙子」？名字要一字不差。"]);
}

#[test]
fn a_name_like_no_monster_gets_no_guess() {
    // Arrange
    let config = listing(true, &["大老虎"]);

    // Act
    let lines = lines(&config);

    // Assert
    assert_eq!(lines, ["仙侣助手：打怪过滤里的「大老虎」没有这种怪，名字要一字不差。"]);
}

#[test]
fn a_list_that_is_switched_off_is_not_checked() {
    // Arrange
    let config = listing(false, &["白华仙子"]);

    // Act
    let lines = lines(&config);

    // Assert
    assert!(lines.is_empty());
}
