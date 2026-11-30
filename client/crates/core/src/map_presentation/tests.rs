use super::*;

#[test]
fn level_up_tip_uses_the_exact_source_text() {
    // Arrange
    let level = 12;

    // Act
    let text = level_up_tip(level);

    // Assert
    assert_eq!(text, "恭喜升级！请查看 12 级提示。");
}

#[test]
fn a_shown_level_up_tip_reports_its_message_until_dismissed() {
    // Arrange
    let mut tip = LevelUpTip::default();
    tip.show(7);
    let shown = tip.message();

    // Act
    tip.dismiss();

    // Assert
    assert_eq!(shown.as_deref(), Some("恭喜升级！请查看 7 级提示。"));
    assert_eq!(tip.message(), None);
}

#[test]
fn a_later_level_up_replaces_the_visible_tip() {
    // Arrange
    let mut tip = LevelUpTip::default();
    tip.show(7);

    // Act
    tip.show(8);

    // Assert
    assert_eq!(tip.message(), Some(level_up_tip(8)));
}

#[test]
fn the_tip_sound_is_the_message_tip_source_wav() {
    // Arrange / Act
    let sound = LEVEL_UP_TIP_SOUND_SOURCE;

    // Assert
    assert_eq!(sound, "\\Sound\\效果\\006.wav");
}
