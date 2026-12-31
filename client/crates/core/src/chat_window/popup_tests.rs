use super::*;
use crate::chat_route::{chat_channel, push_capped_line};
use crate::event::UiEvent;
use crate::{ChatLine, SystemLineKind, UiModel, WorldSnapshot};

fn say(world: &mut WorldSnapshot, channel: u8, from: &str, text: &str) {
    let line = ChatLine {
        channel,
        from: from.into(),
        text: text.into(),
        ..Default::default()
    };
    push_capped_line(std::sync::Arc::make_mut(&mut world.chat_log), line);
}

fn day(day: u8) -> Moment {
    Moment {
        unix: 1_800_000_000 + u64::from(day) * 86_400,
        month: 1,
        day,
        minute_of_day: 600,
    }
}

/// Two lines of the 14th from an earlier run and one of the 15th.
fn two_days() -> (UiModel, WorldSnapshot) {
    let (mut model, mut world) = (UiModel::default(), WorldSnapshot::default());
    world.char.name = "我".into();
    say(&mut world, chat_channel::WORLD, "甲", "收宝石");
    say(&mut world, chat_channel::WORLD, "Tom", "Hello");
    model.chat_window.observe(&world.chat_log, "我", day(14));
    let stored = model.chat_window.history.take_changed().unwrap();
    model = UiModel::default();
    model.chat_window.history.restore(&stored, day(15).unix);
    world.chat_log = Default::default();
    say(&mut world, chat_channel::WORLD, "乙", "早");
    model.chat_window.observe(&world.chat_log, "我", day(15));
    (model, world)
}

fn texts(entries: &[ListedLine<'_>]) -> Vec<String> {
    let text = |entry: &ListedLine<'_>| match entry {
        ListedLine::Line { line, .. } => line.text.clone(),
        ListedLine::Day(day) => format!("[{day}]"),
    };
    entries.iter().map(text).collect()
}

#[test]
fn every_day_begins_with_its_date() {
    // Arrange
    let (model, world) = two_days();

    // Act
    let entries = log_entries(&model, &world);

    // Assert
    assert_eq!(texts(&entries), ["早", "[今天]", "Hello", "收宝石", "[1-14]"]);
}

#[test]
fn the_search_looks_at_names_and_text_in_any_case() {
    // Arrange
    let (mut model, world) = two_days();

    // Act
    let found = ["hello", "tom", "宝石", "没有"].map(|words| {
        crate::reduce(&mut model, UiEvent::ChatSearch(words.into()));
        texts(&log_entries(&model, &world))
    });

    // Assert
    assert_eq!(found[0], ["Hello", "[1-14]"]);
    assert_eq!(found[1], ["Hello", "[1-14]"]);
    assert_eq!(found[2], ["收宝石", "[1-14]"]);
    assert!(found[3].is_empty());
}

#[test]
fn the_system_tab_can_show_one_kind_of_line() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), WorldSnapshot::default());
    say(&mut world, chat_channel::SYSTEM, "", "公告");
    std::sync::Arc::make_mut(&mut world.chat_log)[0].system_kind = SystemLineKind::Announcement;
    say(&mut world, chat_channel::SYSTEM, "", "别的");
    crate::reduce(&mut model, UiEvent::ChatTab(ChatTab::System));

    // Act
    crate::reduce(&mut model, UiEvent::ChatOnlyKind(Some(SystemLineKind::Announcement)));

    // Assert
    assert_eq!(texts(&log_entries(&model, &world)), ["公告"]);
}

#[test]
fn the_popup_stays_on_the_free_part_of_the_screen_at_every_scale() {
    // Arrange
    let place = PopupPlace {
        x: 700.0,
        y: -50.0,
        width: 900.0,
        height: 900.0,
    };

    for scale in [0.8, 1.0, 1.2] {
        // Act
        let fitted = place.fitted(scale);

        // Assert
        assert!(fitted.x >= 0.0 && fitted.x + fitted.width * scale <= 800.01, "{fitted:?}");
        assert!(fitted.y >= 18.0 && fitted.y + fitted.height * scale <= 535.01, "{fitted:?}");
    }
}

#[test]
fn dragging_the_corner_never_moves_the_popup() {
    // Arrange
    let place = PopupPlace::default();

    // Act
    let small = place.resized((-900.0, -900.0), 1.0);
    let large = place.resized((900.0, 900.0), 1.0);

    // Assert
    assert_eq!((small.x, small.y, small.width, small.height), (60.0, 60.0, 360.0, 240.0));
    assert_eq!((large.x, large.y, large.width, large.height), (60.0, 60.0, 740.0, 475.0));
}

#[test]
fn place_size_rows_and_filter_come_back_as_they_were_stored() {
    // Arrange
    let mut model = UiModel::default();
    model.chat_window.popup = PopupPlace {
        x: 12.0,
        y: 30.0,
        width: 400.0,
        height: 300.0,
    };
    model.chat_window.system_box.set_rows(9);
    model.chat_window.system_box.toggle(SystemLineKind::Social);
    let mut restored = UiModel::default();

    // Act
    restore_choices(&mut restored, &encode_choices(&model));

    // Assert
    assert_eq!(restored.chat_window.popup, model.chat_window.popup);
    assert_eq!(restored.chat_window.system_box, model.chat_window.system_box);
}

/// Entries of 1, 2, 3, 1, 2, 3 … rows.
fn height(entry: usize) -> usize {
    entry % 3 + 1
}

#[test]
fn scrolling_up_and_down_goes_row_by_row() {
    // Arrange
    let mut scroll = LogScroll::default();

    // Act
    scroll.up(4, 9, height);
    let up = scroll;
    scroll.down(2, height);
    let down = scroll;
    scroll.down(9, height);

    // Assert
    assert_eq!(up, LogScroll { entries: 2, rows: 1 });
    assert_eq!(down, LogScroll { entries: 1, rows: 1 });
    assert!(scroll.is_at_end());
}

#[test]
fn the_oldest_entry_stops_at_the_upper_edge() {
    // Arrange: 18 rows in all.
    let mut scroll = LogScroll::default();
    scroll.up(100, 9, height);

    // Act
    scroll.limit(5, 9, height);

    // Assert: 5 rows are in view, 13 are below.
    assert_eq!(scroll, LogScroll { entries: 7, rows: 0 });
}

#[test]
fn a_short_list_does_not_scroll() {
    // Arrange
    let mut scroll = LogScroll { entries: 1, rows: 0 };

    // Act
    scroll.limit(50, 9, height);

    // Assert
    assert!(scroll.is_at_end());
}

#[test]
fn new_lines_do_not_move_what_is_being_read() {
    // Arrange
    let mut reading = LogScroll { entries: 2, rows: 1 };
    let mut at_end = LogScroll::default();

    // Act
    reading.keep_reading(3);
    at_end.keep_reading(3);

    // Assert
    assert_eq!(reading, LogScroll { entries: 5, rows: 1 });
    assert!(at_end.is_at_end());
}
