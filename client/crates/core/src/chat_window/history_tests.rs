use super::*;

const NOW: Moment = Moment { unix: 1_800_000_000, month: 1, day: 15, minute_of_day: 600 };

fn said(text: &str) -> ChatLine {
    ChatLine { channel: chat_channel::WORLD, from: "甲".into(), text: text.into(), serial: 5, ..Default::default() }
}

fn days_ago(days: u64) -> Moment {
    Moment { unix: NOW.unix - days * SECONDS_PER_DAY, ..NOW }
}

fn reloaded(history: &mut ChatHistory) -> ChatHistory {
    let stored = history.take_changed().expect("changed");
    let mut again = ChatHistory::default();
    again.restore(&stored, NOW.unix);
    again
}

fn texts(history: &ChatHistory, owner: &str) -> Vec<String> {
    history.past(owner).map(|past| past.line.text.clone()).collect()
}

#[test]
fn a_line_with_tabs_and_line_breaks_comes_back_as_it_was() {
    // Arrange
    let odd = "一\t二\n三\\t四\r";
    let mut history = ChatHistory::default();
    history.record("我", &said(odd), NOW);

    // Act
    let again = reloaded(&mut history);

    // Assert
    assert_eq!(texts(&again, "我"), [odd]);
    assert_eq!(again.past("我").next().unwrap().at, NOW);
}

#[test]
fn lines_older_than_seven_days_are_dropped() {
    // Arrange
    let mut history = ChatHistory::default();
    history.record("我", &said("八天前"), days_ago(8));
    history.record("我", &said("六天前"), days_ago(6));

    // Act
    let again = reloaded(&mut history);

    // Assert
    assert_eq!(texts(&again, "我"), ["六天前"]);
}

#[test]
fn the_oldest_lines_go_when_there_are_too_many() {
    // Arrange
    let mut history = ChatHistory::default();

    // Act
    for index in 0..=HISTORY_LINES {
        history.record("我", &said(&index.to_string()), NOW);
    }

    // Assert
    let texts = texts(&reloaded(&mut history), "我");
    assert_eq!((texts.len(), texts[0].as_str()), (HISTORY_LINES, "1"));
}

#[test]
fn another_character_does_not_see_the_lines() {
    // Arrange
    let mut history = ChatHistory::default();
    history.record("我", &said("早"), NOW);

    // Act
    let again = reloaded(&mut history);

    // Assert
    assert!(texts(&again, "小号").is_empty());
}

#[test]
fn loot_and_system_lines_are_not_kept() {
    // Arrange
    let mut history = ChatHistory::default();
    let loot = ChatLine { channel: chat_channel::SYSTEM, item_receipt: true, ..said("得到") };
    let system = ChatLine { channel: chat_channel::SYSTEM, ..said("提示") };

    // Act
    history.record("我", &loot, NOW);
    history.record("我", &system, NOW);

    // Assert
    assert!(!history.has_changed());
}

#[test]
fn clearing_leaves_nothing_to_store() {
    // Arrange
    let mut history = ChatHistory::default();
    history.record("我", &said("早"), NOW);

    // Act
    history.clear();

    // Assert
    assert_eq!(history.take_changed().as_deref(), Some(""));
}
