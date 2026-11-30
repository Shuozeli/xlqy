use super::model::*;
use xlqy_core::map_presentation::LevelUpTip;

fn shown(level: u8) -> LevelUpTip {
    let mut tip = LevelUpTip::default();
    tip.show(level);
    tip
}

#[test]
fn a_shown_level_tip_paints_the_source_text() {
    // Arrange
    let tip = shown(30);

    // Act
    let message = visible_message(&tip, false);

    // Assert
    assert_eq!(message.as_deref(), Some("恭喜升级！请查看 30 级提示。"));
}

#[test]
fn a_server_prompt_keeps_the_shared_message_tip() {
    // Arrange
    let tip = shown(30);

    // Act
    let message = visible_message(&tip, true);

    // Assert
    assert_eq!(message, None);
}

#[test]
fn a_hidden_level_tip_paints_nothing() {
    // Arrange
    let tip = LevelUpTip::default();

    // Act
    let message = visible_message(&tip, false);

    // Assert
    assert_eq!(message, None);
}

#[test]
fn either_tip_button_closes_it() {
    // Arrange
    let clicks = [(true, false), (false, true), (false, false)];

    // Act
    let closed = clicks.map(closes);

    // Assert
    assert_eq!(closed, [true, true, false]);
}
