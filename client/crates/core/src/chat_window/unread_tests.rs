use super::*;
use crate::chat_route::{chat_channel, push_capped_line};
use crate::event::{ChatFocus, UiEvent};
use crate::{ChatLine, UiModel, WindowId, WorldSnapshot};

fn say(world: &mut WorldSnapshot, channel: u8, from: &str, to: &str, text: &str) {
    let line = ChatLine {
        channel,
        from: from.into(),
        to: to.into(),
        text: text.into(),
        ..Default::default()
    };
    push_capped_line(std::sync::Arc::make_mut(&mut world.chat_log), line);
}

fn world() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "我".into();
    world
}

/// The popup is closed: nothing counts as read.
fn folded_model() -> UiModel {
    let mut model = UiModel::default();
    model.chat_window.folded = true;
    model
}

fn look(model: &mut UiModel, world: &WorldSnapshot) {
    model.chat_window.observe(&world.chat_log, "我", Moment::default());
}

#[test]
fn private_lines_and_lines_naming_me_are_counted() {
    // Arrange
    let (mut world, mut model) = (world(), folded_model());
    say(&mut world, chat_channel::PRIVATE, "甲", "我", "在吗");
    say(&mut world, chat_channel::WORLD, "乙", "", "@我 来一下");
    say(&mut world, chat_channel::WORLD, "乙", "", "收宝石");
    say(&mut world, chat_channel::WORLD, "我", "", "@我 自言自语");

    // Act
    look(&mut model, &world);

    // Assert
    assert_eq!(unread_marks(&model, &world), 2);
}

#[test]
fn opening_the_tab_that_shows_the_line_takes_the_mark_away() {
    // Arrange
    let (mut world, mut model) = (world(), folded_model());
    say(&mut world, chat_channel::WORLD, "乙", "", "@我 来一下");
    look(&mut model, &world);
    model.chat_window.folded = false;

    // Act
    model.chat_window.tab = ChatTab::Team;
    look(&mut model, &world);
    let on_another_tab = unread_marks(&model, &world);
    model.chat_window.tab = ChatTab::World;
    look(&mut model, &world);

    // Assert
    assert_eq!((on_another_tab, unread_marks(&model, &world)), (1, 0));
}

#[test]
fn an_answer_shows_that_the_talk_was_read() {
    // Arrange
    let (mut world, mut model) = (world(), folded_model());
    say(&mut world, chat_channel::PRIVATE, "甲", "我", "在吗");
    say(&mut world, chat_channel::PRIVATE, "乙", "我", "在吗");
    look(&mut model, &world);

    // Act
    say(&mut world, chat_channel::PRIVATE, "我", "甲", "在");
    look(&mut model, &world);

    // Assert
    assert_eq!(unread_marks(&model, &world), 1);
}

#[test]
fn the_list_of_people_reads_no_line() {
    // Arrange
    let (mut world, mut model) = (world(), folded_model());
    say(&mut world, chat_channel::PRIVATE, "甲", "我", "在吗");
    model.chat_window.folded = false;
    model.chat_window.tab = ChatTab::Private;
    crate::reduce(&mut model, UiEvent::ChatPeople);

    // Act
    look(&mut model, &world);

    // Assert
    assert_eq!(unread_marks(&model, &world), 1);
}

#[test]
fn what_is_put_into_the_line_leaves_the_cursor_in_the_popup() {
    // Arrange
    let mut model = UiModel::default();
    crate::reduce(&mut model, UiEvent::ChatFocus(ChatFocus::Popup));

    // Act
    crate::reduce(&mut model, UiEvent::ChatMention("甲".into()));

    // Assert
    assert_eq!(model.chat_focus, ChatFocus::Popup);
    assert_eq!(model.chat_draft, "@甲 ");
}

#[test]
fn closing_the_popup_gives_the_keys_back() {
    // Arrange
    let mut model = UiModel::default();
    crate::reduce(&mut model, UiEvent::ToggleWindow(WindowId::Chat));
    crate::reduce(&mut model, UiEvent::ChatFocus(ChatFocus::Popup));

    // Act
    crate::reduce(&mut model, UiEvent::CloseWindow(WindowId::Chat));

    // Assert
    assert_eq!(model.chat_focus, ChatFocus::None);
}
