use std::sync::Arc;

use xlqy_core::chat_window::Moment;
use xlqy_core::ItemInstance;

use super::*;

const NOON: Moment = Moment { unix: 1_000_000, month: 12, day: 27, minute_of_day: 720 };

fn say(serial: u64, channel: u8, from: &str, to: &str, text: &str) -> ChatLine {
    ChatLine { serial, channel, from: from.into(), to: to.into(), text: text.into(), ..Default::default() }
}

fn world(lines: Vec<ChatLine>) -> WorldSnapshot {
    let mut world = WorldSnapshot { chat_log: lines.into(), ..Default::default() };
    world.char.name = "我".into();
    world
}

/// The page after `verbs`, with every line noted at noon.
fn page(world: &WorldSnapshot, verbs: &[(&str, &str, i32)]) -> (Value, UiModel) {
    let (mut page, mut model) = (ChatPage::default(), UiModel::default());
    for (verb, arg, a) in verbs {
        let cmd = MobileCmd { verb: (*verb).into(), arg: (*arg).into(), a: *a, b: 0 };
        for event in page.events(&cmd, world).expect("a verb of the page") {
            xlqy_core::reduce_with_world(&mut model, event, world);
        }
    }
    model.chat_window.observe(&world.chat_log, "我", NOON);
    (page.project(world, &model), model)
}

/// The lines of the page without the dates between the days.
fn lines(chat: &Value) -> Vec<Value> {
    let rows = chat["lines"].as_array().expect("lines");
    rows.iter().filter(|row| row.get("day").is_none()).cloned().collect()
}

#[test]
fn a_tab_shows_its_own_lines_and_speaks_on_its_channel() {
    // Arrange
    let world = world(vec![say(1, 0, "甲", "", "收宝石"), say(2, 3, "乙", "", "集合")]);

    // Act
    let (chat, _) = page(&world, &[("chat_tab", "", 3)]);

    // Assert
    assert_eq!(chat["tab"], 3);
    assert_eq!(chat["channelId"], 3);
    assert_eq!(chat["lines"][0], json!({ "day": "今天" }));
    assert_eq!(lines(&chat).len(), 1);
    assert_eq!(lines(&chat)[0]["label"], "12:00 [队伍] 乙：集合");
}

#[test]
fn private_talks_are_listed_with_what_is_unread() {
    // Arrange
    let world = world(vec![say(1, 5, "甲", "我", "在吗"), say(2, 5, "乙", "我", "来")]);

    // Act
    let (chat, _) = page(&world, &[]);
    let (open, _) = page(&world, &[("chat_partner", "甲", 0)]);

    // Assert
    assert_eq!((&chat["talks"], &chat["unread"]), (&json!([["乙", 1], ["甲", 1]]), &json!(2)));
    assert_eq!((&open["target"], &lines(&open)[0]["text"]), (&json!("甲"), &json!("在吗")));
    assert_eq!(lines(&open).len(), 1);
}

#[test]
fn a_place_in_a_line_can_be_walked_to() {
    // Arrange
    let mut world = world(vec![say(1, 0, "甲", "", "首领在[杭州城 (1280, 640)]")]);
    world.char.map = "杭州城".into();
    let (chat, _) = page(&world, &[]);
    let place = lines(&chat)[0]["links"][0]["place"].as_str().expect("a place").to_owned();

    // Act
    let cmd = MobileCmd { verb: "chat_place".into(), arg: place, a: 0, b: 0 };
    let events = ChatPage::default().events(&cmd, &world).expect("an event");
    let sent = xlqy_core::reduce_with_world(&mut UiModel::default(), events[0].clone(), &world);

    // Assert
    assert_eq!(lines(&chat)[0]["links"][0]["text"], "去 杭州城 10,10");
    assert!(!sent.is_empty(), "nobody walks");
}

#[test]
fn a_shown_item_can_be_looked_at() {
    // Arrange
    let mut line = say(1, 0, "甲", "", "看[青锋剑]");
    line.shown = Some(Arc::new(ItemInstance { name: "青锋剑".into(), qty: 1, ..Default::default() }));

    // Act
    let (chat, _) = page(&world(vec![line]), &[]);

    // Assert
    let link = &lines(&chat)[0]["links"][0];
    assert_eq!(link["text"], "看 [青锋剑]");
    assert!(link["hint"].as_array().is_some_and(|lines| !lines.is_empty()));
}

#[test]
fn show_puts_the_name_behind_what_is_already_written() {
    // Arrange
    let mut world = world(Vec::new());
    world.bag = vec![ItemInstance { i: 4, name: "兽魂石".into(), qty: 9, ..Default::default() }];

    // Act
    let (chat, _) = page(&world, &[("chat_draft", "出", 0), ("chat_show", "bag:4", 0)]);

    // Assert
    assert_eq!((&chat["draft"], &chat["inserted"]), (&json!("出[兽魂石]"), &json!(1)));
}

#[test]
fn an_at_sign_offers_names_and_a_chosen_one_goes_into_the_line() {
    // Arrange
    let world = world(vec![say(1, 0, "云游子", "", "早")]);

    // Act
    let (typed, _) = page(&world, &[("chat_draft", "你好@", 0)]);
    let (chosen, _) = page(&world, &[("chat_draft", "你好@", 0), ("chat_mention", "云游子", 0)]);

    // Assert
    assert_eq!(typed["mentions"], json!(["云游子"]));
    assert_eq!((&chosen["draft"], &chosen["mentions"]), (&json!("你好@云游子 "), &json!([])));
}

#[test]
fn a_line_that_names_me_is_marked() {
    // Arrange
    let mut world = world(vec![say(1, 0, "甲", "", "@我 来"), say(2, 0, "甲", "", "早")]);
    world.char.name = "我".into();

    // Act
    let (chat, _) = page(&world, &[]);

    // Assert
    assert_eq!(
        (&lines(&chat)[0]["mention"], &lines(&chat)[1]["mention"]),
        (&json!(true), &json!(false))
    );
}

#[test]
fn older_lines_come_a_page_at_a_time() {
    // Arrange
    let lines = (1..=100).map(|n| say(n, 0, "甲", "", &n.to_string())).collect();
    let world = world(lines);

    // Act
    let (first, _) = page(&world, &[]);
    let (more, _) = page(&world, &[("chat_older", "", 0)]);

    // Assert
    // The day stands above the oldest of the hundred.
    assert_eq!(
        (first["lines"].as_array().map(Vec::len), &first["older"]),
        (Some(PAGE), &json!(true))
    );
    assert_eq!((more["lines"].as_array().map(Vec::len), &more["older"]), (Some(101), &json!(false)));
}

#[test]
fn the_search_leaves_the_lines_with_the_words() {
    // Arrange
    let world = world(vec![say(1, 0, "甲", "", "收宝石"), say(2, 0, "乙", "", "早")]);

    // Act
    let (chat, _) = page(&world, &[("chat_search", "宝石", 0)]);

    // Assert
    let lines = chat["lines"].as_array().expect("lines");
    assert_eq!(lines.len(), 2, "the day and one line");
    assert_eq!((&lines[1]["text"], &chat["search"]), (&json!("收宝石"), &json!("宝石")));
}

#[test]
fn a_kind_of_system_line_can_be_listed_alone() {
    // Arrange
    let of = |serial, kind| ChatLine {
        system_kind: kind,
        ..say(serial, 6, "", "", "话")
    };
    let world = world(vec![
        of(1, xlqy_core::SystemLineKind::Gain),
        of(2, xlqy_core::SystemLineKind::Refusal),
    ]);

    // Act
    let (all, _) = page(&world, &[("chat_tab", "", 6)]);
    let (gains, _) = page(&world, &[("chat_tab", "", 6), ("chat_kind", "", 2)]);

    // Assert
    assert_eq!(
        (all["lines"].as_array().map(Vec::len), gains["lines"].as_array().map(Vec::len)),
        (Some(3), Some(2))
    );
    assert_eq!((&all["kinds"]["only"], &gains["kinds"]["only"]), (&json!(-1), &json!(2)));
}

#[test]
fn a_kind_left_out_of_the_box_stays_on_the_page() {
    // Arrange
    let line = ChatLine {
        system_kind: xlqy_core::SystemLineKind::Gain,
        ..say(1, 6, "", "", "经验")
    };
    let celebration = ChatLine {
        system_kind: xlqy_core::SystemLineKind::Celebration,
        ..say(2, 6, "", "", "恭喜『甲』获得神兵")
    };
    let announcement = ChatLine {
        system_kind: xlqy_core::SystemLineKind::Announcement,
        ..say(3, 6, "", "", "服务器即将维护")
    };
    let world = world(vec![line, celebration, announcement]);

    // Act
    let (chat, model) = page(&world, &[("chat_tab", "", 6), ("chat_box_short", "", 0)]);
    let (important, imp_model) = page(&world, &[("chat_tab", "", 6), ("chat_box_preset", "", 2)]);

    // Assert
    assert_eq!(
        (&chat["kinds"]["short"], &chat["kinds"]["preset"], &chat["kinds"]["box"][0][1], &chat["kinds"]["box"][5][1]),
        (&json!(true), &json!(1), &json!(false), &json!(false))
    );
    assert_eq!(chat["lines"].as_array().map(Vec::len), Some(4));
    assert!(!model.chat_window.system_box.shows(&world.chat_log[0]));
    assert!(!model.chat_window.system_box.shows(&world.chat_log[1]));
    assert!(model.chat_window.system_box.shows(&world.chat_log[2]));

    assert_eq!((&important["kinds"]["preset"], &important["kinds"]["short"]), (&json!(2), &json!(false)));
    assert!(!imp_model.chat_window.system_box.shows(&world.chat_log[1]));
    assert!(imp_model.chat_window.system_box.shows(&world.chat_log[2]));
    assert_ne!(chat["lines"][2]["color"], chat["lines"][3]["color"]);
}

#[test]
fn the_people_around_are_listed_without_me() {
    // Arrange
    let mut world = world(Vec::new());
    let near = |name: &str| xlqy_core::NearbyPlayer {
        id: name.into(),
        name: name.into(),
        level: 31,
        prof: "道家".into(),
    };
    world.nearby = vec![near("我"), near("云游子")];

    // Act
    let (closed, _) = page(&world, &[]);
    let (open, _) = page(&world, &[("chat_people", "", 0)]);

    // Assert
    assert_eq!(closed["people"], Value::Null);
    assert_eq!(open["people"], json!([{ "name": "云游子", "level": 31, "prof": "道家" }]));
}
