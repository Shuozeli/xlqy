use super::*;
use crate::i18n::{with_ui_locale, Locale};
use crate::v3_ui::rules_tests::{numbers, rules};
use crate::welfare::WelfareSeasonLevel;

#[test]
fn a_milestone_tells_whether_it_is_reached_and_claimed() {
    // Arrange
    let level = |level, major, claimed| WelfareSeasonLevel {
        level,
        major,
        claimed,
        contents: format!("奖励{level}"),
        ..Default::default()
    };
    let welfare = WelfareStatus {
        season_level: 12,
        season_levels: vec![level(9, false, true), level(10, true, true), level(25, true, false)],
        ..Default::default()
    };
    // Act
    let shown = season_milestones(&welfare);
    // Assert
    let states: Vec<_> = shown.iter().map(|m| (m.level, m.reached, m.claimed)).collect();
    assert_eq!(states, [(10, true, true), (25, false, false)]);
    assert_eq!(shown[1].contents, "奖励25");
}

#[test]
fn the_declared_milestones_show_before_the_first_status() {
    // Arrange
    let welfare = WelfareStatus::default();
    let rules = rules("goals/weekly_season.json");
    // Act
    let shown = with_ui_locale(Locale::ZhCn, || season_milestones(&welfare));
    // Assert: 「称号与」 stands for the title, the kinds of one gem are one.
    let levels = rules["season"]["levels"].as_array().expect("a list");
    let expected: Vec<(u64, u64)> = levels
        .iter()
        .filter(|level| level["major"] == true)
        .map(|level| {
            let rewards = level["rewards"].as_array().expect("a list");
            let items = rewards.iter().filter_map(|reward| reward["count"].as_u64());
            (level["level"].as_u64().expect("a level"), items.sum())
        })
        .collect();
    let shown: Vec<(u64, u64)> = shown
        .iter()
        .map(|m| (m.level.into(), numbers(&m.contents)[0] as u64))
        .collect();
    assert_eq!(shown, expected);
}
