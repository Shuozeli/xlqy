//! 通天塔 wording in English (recording review 2026-11-19): the page title
//! said "Tower of Babel" while the 活动大使 menu said "Sky Tower", and the
//! 扫荡 line composed into the tower page stayed Chinese.

use super::*;

const PAGE: &str = "通天塔共{}层，每周一00:00重置，按本周最高层发周奖励。<BR>本周最高第{}层，历史最高第{}层，下次从第{}层开始。<BR>开启1次收{}钱，可以一直往上打，队员不收。<BR>{}。";

#[test]
fn every_english_entry_names_the_tower_sky_tower() {
    // Arrange
    let tower = ENTRIES
        .iter()
        .filter(|entry| entry.locale == "en" && entry.source.contains("通天塔"));

    // Act: every entry about the tower except the `/tower` command spelling.
    let other: Vec<_> = tower
        .filter(|entry| !entry.target.contains("Sky Tower") && !entry.target.contains("/tower"))
        .map(|entry| (entry.domain, entry.source, entry.target))
        .collect();

    // Assert
    assert!(other.is_empty(), "another tower name: {other:#?}");
}

#[test]
fn a_message_composed_into_the_tower_page_is_translated_too() {
    // Arrange: the page as `tower_text` formats it for a character that did
    // not climb last week.
    let formatted = PAGE
        .replacen("{}", "30", 1)
        .replacen("{}", "0", 1)
        .replacen("{}", "12", 1)
        .replacen("{}", "1", 1)
        .replacen("{}", "50000", 1)
        .replacen("{}", "上周未登塔，本周不能扫荡", 1);

    // Act
    let english = system_text_match(Locale::En, &formatted).expect("tower page template");

    // Assert
    assert!(!text::contains_cjk(&english), "{english}");
    assert!(english.contains("Sky Tower"), "{english}");
    assert!(english.contains("cannot sweep this week."), "{english}");
    assert!(!english.contains(".."), "{english}");
}

#[test]
fn the_sweep_line_alone_is_translated() {
    // Arrange
    let line = "上周未登塔，本周不能扫荡";

    // Act
    let english = system_text_match(Locale::En, line);

    // Assert
    assert_eq!(
        english.as_deref(),
        Some("You did not climb the tower last week, so you cannot sweep this week.")
    );
}
