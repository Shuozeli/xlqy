use super::*;
use crate::chat_route::{chat_channel, push_capped_line};
use crate::ChatLine;

fn log(lines: &[(u8, &str, &str)]) -> Vec<ChatLine> {
    let mut log = Vec::new();
    for (channel, from, to) in lines {
        push_capped_line(
            &mut log,
            ChatLine {
                channel: *channel,
                from: (*from).into(),
                to: (*to).into(),
                text: "话".into(),
                ..Default::default()
            },
        );
    }
    log
}

fn at(minute_of_day: u16) -> Moment {
    Moment { unix: 1_800_000_000, month: 1, day: 15, minute_of_day }
}

fn private_window() -> ChatWindow {
    let mut window = ChatWindow::default();
    window.tab = ChatTab::Private;
    window
}

fn unread(window: &ChatWindow, log: &[ChatLine]) -> Vec<(String, usize)> {
    private_talks(log, "我", window)
        .into_iter()
        .map(|talk| (talk.name, talk.unread))
        .collect()
}

#[test]
fn loot_stays_out_of_the_overview_and_has_its_own_tab() {
    // Arrange
    let mut loot = log(&[(chat_channel::SYSTEM, "", "")]).remove(0);
    loot.item_receipt = true;
    let mut window = ChatWindow::default();

    // Act
    let in_overview = window.shows(&loot, "我", &[true; 7]);
    window.tab = ChatTab::Loot;

    // Assert
    assert!(!in_overview);
    assert!(window.shows(&loot, "我", &[true; 7]));
}

#[test]
fn an_unknown_channel_is_shown_on_no_tab() {
    // Arrange
    let line = log(&[(99, "甲", "")]).remove(0);

    // Act
    let tab = tab_of(&line);

    // Assert
    assert_eq!(tab, None);
}

#[test]
fn private_lines_are_grouped_by_the_other_person_latest_first() {
    // Arrange
    let log = log(&[
        (chat_channel::PRIVATE, "甲", "我"),
        (chat_channel::PRIVATE, "乙", "我"),
        (chat_channel::PRIVATE, "我", "甲"),
        (chat_channel::WORLD, "丙", ""),
    ]);

    // Act
    let talks = unread(&ChatWindow::default(), &log);

    // Assert
    assert_eq!(talks, [("甲".to_owned(), 1), ("乙".to_owned(), 1)]);
}

#[test]
fn reading_one_person_leaves_the_others_unread() {
    // Arrange
    let log = log(&[
        (chat_channel::PRIVATE, "甲", "我"),
        (chat_channel::PRIVATE, "乙", "我"),
    ]);
    let mut window = private_window();
    window.partner = Some("甲".into());

    // Act
    window.observe(&log, "我", at(0));

    // Assert
    assert_eq!(unread(&window, &log), [("乙".to_owned(), 1), ("甲".to_owned(), 0)]);
}

#[test]
fn a_folded_window_reads_nothing() {
    // Arrange
    let log = log(&[(chat_channel::PRIVATE, "甲", "我")]);
    let mut window = private_window();
    window.folded = true;

    // Act
    window.observe(&log, "我", at(0));

    // Assert
    assert_eq!(unread(&window, &log), [("甲".to_owned(), 1)]);
}

#[test]
fn a_new_line_after_clearing_the_log_is_unread_again() {
    // Arrange
    let mut window = private_window();
    window.observe(&log(&[(chat_channel::PRIVATE, "甲", "我")]), "我", at(0));

    // Act
    window.log_cleared();
    let after = log(&[(chat_channel::PRIVATE, "甲", "我")]);

    // Assert
    assert_eq!(unread(&window, &after), [("甲".to_owned(), 1)]);
}

#[test]
fn a_line_keeps_the_time_it_came_in() {
    // Arrange
    let mut window = ChatWindow::default();
    let early = log(&[(chat_channel::WORLD, "甲", "")]);
    let both = log(&[(chat_channel::WORLD, "甲", ""), (chat_channel::WORLD, "乙", "")]);

    // Act
    window.observe(&early, "我", at(750));
    window.observe(&both, "我", at(755));

    // Assert
    assert_eq!([window.time_of(1), window.time_of(2)], [Some(750), Some(755)]);
}

#[test]
fn a_switched_off_channel_leaves_the_overview_but_not_its_own_tab() {
    // Arrange
    let line = log(&[(chat_channel::WORLD, "甲", "")]).remove(0);
    let mut enabled = [true; 7];
    enabled[usize::from(chat_channel::WORLD)] = false;
    let mut window = ChatWindow::default();

    // Act
    let in_overview = window.shows(&line, "我", &enabled);
    window.tab = ChatTab::World;

    // Assert
    assert!(!in_overview);
    assert!(window.shows(&line, "我", &enabled));
}

fn system_text(text: &str) -> Vec<LinePart> {
    let line = ChatLine { channel: chat_channel::SYSTEM, text: text.into(), ..Default::default() };
    line_parts(&line, "我")
}

fn labels(parts: &[LinePart]) -> Vec<String> {
    parts
        .iter()
        .filter_map(|part| match part {
            LinePart::Place(place) => Some(place_label(place)),
            _ => None,
        })
        .collect()
}

#[test]
fn both_ways_of_naming_a_place_show_the_numbers_of_the_minimap() {
    // Arrange
    let text = "首领：武当山 77,203「武当魔尊」、[衡山 (22200, 6100)] 出现";

    // Act
    let parts = system_text(text);

    // Assert
    assert_eq!(labels(&parts), ["武当山 77,203", "衡山 173,95"]);
    assert_eq!(parts.last(), Some(&LinePart::Text(" 出现".into())));
}

#[test]
fn text_with_brackets_or_numbers_but_no_place_stays_text() {
    // Arrange
    let text = "收[强化宝石] 3,4 个，价 12345,1";

    // Act
    let parts = system_text(text);

    // Assert
    assert_eq!(parts, [LinePart::Text(text.into())]);
}

#[test]
fn a_sent_place_is_read_back_as_the_same_place() {
    // Arrange
    let place = crate::v3_ui::UiChatCoord { map_name: "武当山".into(), x: 9_900, y: 13_010 };

    // Act
    let parts = system_text(&place_text(&place));

    // Assert
    assert_eq!(parts, [LinePart::Place(place)]);
}

#[test]
fn my_private_line_names_the_other_person() {
    // Arrange
    let mut line = log(&[(chat_channel::PRIVATE, "我", "甲")]).remove(0);
    line.text = "好".into();

    // Act
    let parts = line_parts(&line, "我");

    // Assert
    assert_eq!(parts[1], LinePart::Name("甲".into()));
}

#[test]
fn an_earlier_run_shows_up_as_past_lines_with_their_date() {
    // Arrange
    let mut before = ChatWindow::default();
    before.observe(&log(&[(chat_channel::PRIVATE, "甲", "我")]), "我", at(750));
    let stored = before.history.take_changed().unwrap();
    let mut window = private_window();
    window.history.restore(&stored, 1_800_000_000);

    // Act
    window.observe(&[], "我", Moment { unix: 1_800_086_400, day: 16, ..at(10) });

    // Assert
    let past: Vec<_> = window.past_lines("我", &[true; 7]).collect();
    assert_eq!(past.len(), 1);
    assert_eq!(window.past_label(past[0].at), "1-15 12:30");
    assert_eq!(unread(&window, &[]), [("甲".to_owned(), 0)]);
}

#[test]
fn a_line_of_the_running_log_is_not_shown_twice() {
    // Arrange
    let mut window = ChatWindow::default();

    // Act
    window.observe(&log(&[(chat_channel::WORLD, "甲", "")]), "我", at(750));

    // Assert
    assert_eq!(window.past_lines("我", &[true; 7]).count(), 0);
}

#[test]
fn the_choices_come_back_as_they_were_stored() {
    // Arrange
    let mut model = crate::UiModel::default();
    model.chat_window.next_text_size();
    model.chat_window.loot_in_overview = true;
    model.chat_channel_enabled[1] = false;
    model.chat_colors[0] = 3;
    let mut again = crate::UiModel::default();

    // Act
    restore_choices(&mut again, &encode_choices(&model));

    // Assert
    assert_eq!(encode_choices(&again), encode_choices(&model));
}

#[test]
fn unreadable_choices_leave_the_defaults() {
    // Arrange
    let mut model = crate::UiModel::default();
    let defaults = encode_choices(&model);

    // Act
    restore_choices(&mut model, "size=400x150\ntext=99\nbackground=65\nfolded=1\noverview=1\ncolors=99,1,1,1,1,1\nfoo");

    // Assert
    assert_eq!(encode_choices(&model), defaults);
}
