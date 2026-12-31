use super::*;
use crate::chat_route::{chat_channel, push_capped_line};
use crate::event::UiEvent;
use crate::{ChatLine, SystemLineKind, UiModel};

fn line(system_kind: SystemLineKind, serial: u64) -> ChatLine {
    ChatLine {
        channel: chat_channel::SYSTEM,
        text: "话".into(),
        system_kind,
        serial,
        ..Default::default()
    }
}

fn observed(model: &mut UiModel, count: usize) -> Vec<ChatLine> {
    let mut log = Vec::new();
    for _ in 0..count {
        push_capped_line(&mut log, line(SystemLineKind::Gain, 0));
    }
    model.chat_window.observe(&log, "我", Moment::default());
    log
}

#[test]
fn nothing_is_hidden_until_the_player_asks_for_it() {
    // Arrange
    let system_box = SystemBox::default();
    let kinds = HIDEABLE_KINDS
        .into_iter()
        .chain([SystemLineKind::Other, SystemLineKind::Announcement]);

    // Act
    let shown = kinds.map(|kind| system_box.shows(&line(kind, 1))).collect::<Vec<_>>();

    // Assert
    assert_eq!(shown, [true; 7]);
}

#[test]
fn the_short_view_leaves_out_experience_and_money_only() {
    // Arrange
    let mut system_box = SystemBox::default();

    // Act
    system_box.toggle_short();

    // Assert
    assert!(system_box.is_short());
    assert!(!system_box.shows(&line(SystemLineKind::Gain, 1)));
    assert!(system_box.shows(&line(SystemLineKind::Refusal, 1)));
    assert!(system_box.shows(&line(SystemLineKind::Other, 1)));
}

#[test]
fn a_second_click_on_the_short_view_brings_the_lines_back() {
    // Arrange
    let mut system_box = SystemBox::default();
    system_box.toggle_short();

    // Act
    system_box.toggle_short();

    // Assert
    assert_eq!(system_box, SystemBox::default());
}

#[test]
fn an_announcement_cannot_be_hidden() {
    // Arrange
    let mut system_box = SystemBox::default();

    // Act
    system_box.toggle(SystemLineKind::Announcement);

    // Assert
    assert!(system_box.shows(&line(SystemLineKind::Announcement, 1)));
}

#[test]
fn an_item_receipt_counts_as_loot() {
    // Arrange
    let mut system_box = SystemBox::default();
    let receipt = ChatLine {
        item_receipt: true,
        ..line(SystemLineKind::Other, 1)
    };

    // Act
    system_box.toggle(SystemLineKind::Loot);

    // Assert
    assert!(!system_box.shows(&receipt));
}

#[test]
fn clearing_empties_the_box_and_keeps_the_log() {
    // Arrange
    let mut model = UiModel::default();
    let log = observed(&mut model, 3);

    // Act
    crate::reduce(&mut model, UiEvent::SystemBoxClear);

    // Assert
    let system_box = &model.chat_window.system_box;
    assert!(log.iter().all(|line| !system_box.shows(line)));
    assert!(system_box.shows(&line(SystemLineKind::Gain, 4)));
    assert!(log.iter().all(|line| model.chat_window.shows(line, "我", &[true; 7])));
}

#[test]
fn a_new_log_shows_again_after_clearing() {
    // Arrange
    let mut model = UiModel::default();
    observed(&mut model, 3);
    crate::reduce(&mut model, UiEvent::SystemBoxClear);

    // Act
    let log = observed(&mut model, 1);

    // Assert
    assert!(model.chat_window.system_box.shows(&log[0]));
}

#[test]
fn the_rows_stay_between_three_and_twelve() {
    // Arrange
    let mut system_box = SystemBox::default();
    let before = system_box.rows();

    // Act
    let rows = [0, 7, 200].map(|rows| {
        system_box.set_rows(rows);
        system_box.rows()
    });

    // Assert
    assert_eq!(before, 6);
    assert_eq!(rows, [MIN_ROWS, 7, MAX_ROWS]);
}
