use super::{line_parts, mention_choices, with_mention, LinePart};
use crate::{ChatLine, UiEvent, UiModel, WorldSnapshot};

/// One stored line of 云游子.
const HISTORY: &str = "我\t1800000000\t1\t15\t750\t0\t云游子\t\t早\n";

fn said(from: &str, text: &str) -> ChatLine {
    ChatLine { from: from.into(), text: text.into(), ..Default::default() }
}

fn world_with(speakers: &[&str]) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "我".into();
    let log = std::sync::Arc::make_mut(&mut world.chat_log);
    log.extend(speakers.iter().map(|name| said(name, "早")));
    world
}

fn writing(draft: &str) -> UiModel {
    UiModel { chat_draft: draft.into(), ..Default::default() }
}

#[test]
fn my_name_after_an_at_sign_stands_out() {
    // Arrange
    let line = said("甲", "@我 来打首领");

    // Act
    let parts = line_parts(&line, "我");

    // Assert
    assert_eq!(parts[2..], [LinePart::Mention("@我".into()), LinePart::Text(" 来打首领".into())]);
}

#[test]
fn another_name_after_an_at_sign_is_plain_text() {
    // Arrange
    let line = said("甲", "@乙 来打首领");

    // Act
    let parts = line_parts(&line, "我");

    // Assert
    assert_eq!(parts[2..], [LinePart::Text("@乙 来打首领".into())]);
}

#[test]
fn an_at_sign_offers_who_spoke_last_first_and_never_me() {
    // Arrange
    let world = world_with(&["甲", "乙", "我", "甲"]);

    // Act
    let names = mention_choices(&writing("你好@"), &world);

    // Assert
    assert_eq!(names, ["甲", "乙"]);
}

#[test]
fn the_letters_after_the_at_sign_narrow_the_names() {
    // Arrange
    let world = world_with(&["云游子", "青锋"]);

    // Act
    let names = mention_choices(&writing("@游"), &world);

    // Assert
    assert_eq!(names, ["云游子"]);
}

#[test]
fn who_spoke_before_the_last_login_is_offered_too() {
    // Arrange
    let world = world_with(&["甲"]);
    let mut model = writing("@");
    model.chat_window.history.restore(HISTORY, 1_800_000_000);

    // Act
    let names = mention_choices(&model, &world);

    // Assert
    assert_eq!(names, ["甲", "云游子"]);
}

#[test]
fn a_finished_mention_offers_nothing() {
    // Arrange
    let world = world_with(&["甲"]);

    // Act
    let names = mention_choices(&writing("@甲 "), &world);

    // Assert
    assert!(names.is_empty());
}

#[test]
fn a_chosen_name_takes_the_place_of_the_letters_typed() {
    // Arrange
    let draft = "你好@游";

    // Act
    let draft = with_mention(draft, "云游子");

    // Assert
    assert_eq!(draft, "你好@云游子 ");
}

#[test]
fn a_mention_goes_into_the_line_being_written() {
    // Arrange
    let mut model = UiModel { chat_draft: "组队吗".into(), ..Default::default() };

    // Act
    crate::reduce(&mut model, UiEvent::ChatMention("甲".into()));

    // Assert
    assert_eq!(model.chat_draft, "组队吗@甲 ");
    assert_eq!(model.chat_focus, crate::ChatFocus::Draft);
}
