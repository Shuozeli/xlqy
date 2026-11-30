use super::reasons_action::ACTION_REASONS;
use super::reasons_commerce::COMMERCE_REASONS;
use super::reasons_world::WORLD_REASONS;
use crate::action_feedback::{rejection_message, UNKNOWN_REASON_MESSAGE};

/// `format!`-built server reasons (skills.rs upgrade checks, life-skill
/// gating) with a representative value.
const FORMATTED_REASONS: &[&str] = &[
    "Need 400 proficiency",
    "Need 5 school points",
    "Need 12 numen",
    "Need level 80",
    "Need level 3 天默人间",
    "player-level-too-low:20",
    "refine-player-level-too-low:30",
    "sublime-player-level-too-low:45",
    "missing-material:铁矿石",
    "missing-item:无瑕升级宝石",
    "Unknown learned skill identity '儒家/火系/014'",
];

fn all_reasons() -> impl Iterator<Item = &'static str> {
    ACTION_REASONS
        .iter()
        .chain(COMMERCE_REASONS)
        .chain(WORLD_REASONS)
        .chain(FORMATTED_REASONS)
        .copied()
}

fn is_chinese(ch: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&ch)
}

#[test]
fn every_inventoried_server_reason_has_specific_chinese_text() {
    for reason in all_reasons() {
        // Arrange / Act
        let text = rejection_message(reason);

        // Assert
        assert!(text.chars().any(is_chinese), "{reason:?} -> {text:?}");
        assert_ne!(text, UNKNOWN_REASON_MESSAGE, "{reason:?} is unmapped");
        assert!(
            !text.chars().any(|ch| ch.is_ascii_lowercase()),
            "{reason:?} -> {text:?} still contains English"
        );
    }
}

#[test]
fn inventoried_reason_lists_have_no_duplicates() {
    // Arrange
    let mut reasons: Vec<&str> = all_reasons().collect();
    let total = reasons.len();

    // Act
    reasons.sort_unstable();
    reasons.dedup();

    // Assert
    assert_eq!(reasons.len(), total);
}

#[test]
fn unknown_english_reasons_use_the_generic_chinese_fallback() {
    for reason in [
        "some-future-reason",
        "Need NaN proficiency",
        "Need level x 先修技能",
        "selected source creation map '杭州' is not loaded",
    ] {
        // Arrange / Act
        let text = rejection_message(reason);

        // Assert
        assert_eq!(text, UNKNOWN_REASON_MESSAGE, "{reason:?}");
    }
}

#[test]
fn chinese_server_reasons_are_shown_unchanged() {
    for reason in [
        "帮派人数已满",
        "你的PK值超过20无法交易",
        "需要青铜钥匙",
        "摆摊位置距离NPC太近",
    ] {
        // Arrange / Act
        let text = rejection_message(reason);

        // Assert
        assert_eq!(text, reason);
    }
}

#[test]
fn blank_reason_uses_the_empty_reason_message() {
    // Arrange
    let reason = "  ";

    // Act
    let text = rejection_message(reason);

    // Assert
    assert_eq!(text, crate::action_feedback::EMPTY_REASON_MESSAGE);
}
