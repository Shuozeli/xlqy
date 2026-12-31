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

#[test]
fn only_filtered_monsters_for_ten_seconds_are_told_once() {
    // Arrange
    let mut notice = FilteredOut::default();
    let mut told = Vec::new();

    // Act
    for second in 0..60 {
        notice.observe(1, second * 1_000, true);
        if notice.take().is_some() {
            told.push(second);
        }
    }

    // Assert
    assert_eq!(told, [10]);
}

#[test]
fn a_monster_to_fight_starts_the_wait_again() {
    // Arrange
    let mut notice = FilteredOut::default();
    notice.observe(1, 0, true);
    notice.observe(1, 9_000, false);

    // Act
    notice.observe(1, 12_000, true);

    // Assert
    assert!(notice.take().is_none());
}

#[test]
fn a_new_run_is_told_again() {
    // Arrange
    let mut notice = FilteredOut::default();
    notice.observe(1, 0, true);
    notice.observe(1, 10_000, true);
    notice.take();

    // Act
    notice.observe(2, 20_000, true);
    notice.observe(2, 30_000, true);

    // Assert
    assert!(notice.take().is_some());
}
