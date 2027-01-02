//! 挂机设置 pages: 目标过滤, 打坐, 逃跑, 效率保护, 自动聊天.

use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::*;
use crate::game::{AssistantConfigAction, AssistantPageEdit as Edit};
use crate::projection::AssistantPagesView;
use crate::testing::assistant_with_config;
use crate::GameEvent;

fn edit(client: &mut WebClient, page: Edit) {
    game(
        client,
        GameEvent::AssistantConfig(AssistantConfigAction::Page(page)),
    );
}

fn synced() -> WebClient {
    let mut client = in_world(&[], &[]);
    client.on_message(&assistant_with_config(5));
    drain(&mut client);
    client
}

fn pages(client: &WebClient) -> AssistantPagesView {
    crate::projection::project_app(client)
        .play
        .unwrap()
        .assistant
        .config
        .pages
}

fn saved_config(client: &mut WebClient) -> Vec<u8> {
    game(
        client,
        GameEvent::AssistantConfig(AssistantConfigAction::Save),
    );
    drain(client).remove(0)
}

#[test]
fn the_pages_project_the_server_defaults() {
    // Arrange / Act
    let client = synced();

    // Assert
    let view = pages(&client);
    let titles: Vec<_> = view.filters.iter().map(|f| f.title.as_str()).collect();
    assert_eq!(titles, ["拾取过滤", "打怪过滤", "采集过滤", "挖矿过滤"]);
    assert_eq!(view.filters[1].activity, 4);
    assert!(view.legacy_filters.is_empty());
    assert_eq!(view.meditation[3].label, "宠血");
    assert_eq!(view.escape[0].label, "遇绿怪逃跑");
    assert_eq!(view.chat_channels[0], "公聊");
    assert!(view.efficiency_intervals.contains(&60));
}

#[test]
fn a_combat_name_filter_is_saved_with_its_switch() {
    // Arrange
    let mut client = synced();
    edit(
        &mut client,
        Edit::FilterLines {
            activity: 4,
            lines: "山贼\n野狼".into(),
        },
    );
    edit(
        &mut client,
        Edit::FilterEnabled {
            activity: 4,
            enabled: true,
        },
    );

    // Act
    let frame = saved_config(&mut client);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();
    let config = wrapper
        .msg_as_c2s_assistant_update_config()
        .unwrap()
        .config()
        .unwrap();
    let combat = config
        .activities()
        .unwrap()
        .iter()
        .find(|a| a.kind() == p::AssistantActivityKind::Combat)
        .expect("combat activity");
    let names: Vec<_> = combat
        .filter()
        .unwrap()
        .include_exact_names()
        .unwrap()
        .iter()
        .collect();
    assert_eq!(names, ["山贼", "野狼"]);
    let view = pages(&client);
    assert!(view.filters[1].enabled);
    assert_eq!(view.filters[1].lines, "山贼\n野狼");
}

#[test]
fn meditation_escape_and_efficiency_edit_the_protection_draft() {
    // Arrange
    let mut client = synced();

    // Act
    edit(
        &mut client,
        Edit::Meditation {
            row: 0,
            enabled: true,
            threshold: 30,
        },
    );
    edit(
        &mut client,
        Edit::EscapeColor {
            row: 3,
            enabled: true,
        },
    );
    edit(
        &mut client,
        Edit::Efficiency {
            enabled: true,
            interval_seconds: 120,
        },
    );
    edit(
        &mut client,
        Edit::EscapeColor {
            row: 9,
            enabled: true,
        },
    );

    // Assert
    let view = pages(&client);
    assert!(view.meditation[0].enabled);
    assert_eq!(view.meditation[0].threshold, 30);
    assert!(view.escape[3].on && !view.escape[0].on);
    assert!(view.efficiency_enabled);
    assert_eq!(view.efficiency_interval, 120);
}

#[test]
fn chat_settings_are_saved_in_the_update_frame() {
    // Arrange
    let mut client = synced();
    edit(
        &mut client,
        Edit::Chat {
            enabled: true,
            channel: 4,
            interval_seconds: 90,
            lines: "收徒\n组队".into(),
        },
    );

    // Act
    let frame = saved_config(&mut client);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();
    let chat = wrapper
        .msg_as_c2s_assistant_update_config()
        .unwrap()
        .config()
        .unwrap()
        .chat()
        .unwrap();
    assert_eq!((chat.channel(), chat.interval_seconds()), (4, 90));
    let lines: Vec<_> = chat.lines().unwrap().iter().collect();
    assert_eq!(lines, ["收徒", "组队"]);
}

#[test]
fn the_private_channel_is_not_offered_to_auto_chat() {
    // Arrange
    let mut client = synced();

    // Act
    edit(
        &mut client,
        Edit::Chat {
            enabled: true,
            channel: 5,
            interval_seconds: 60,
            lines: String::new(),
        },
    );

    // Assert
    assert_eq!(pages(&client).chat_channel, 0);
}

#[test]
fn old_filter_rules_are_listed_and_can_be_discarded_in_the_draft() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.on_message(&crate::testing::assistant_with_legacy_filter());
    let before = pages(&client);

    // Act
    edit(&mut client, Edit::DiscardLegacyFilter { activity: 4 });

    // Assert
    assert!(before.filters.is_empty());
    assert_eq!(before.legacy_filters[0].title, "打怪");
    assert!(before.legacy_filters[0]
        .details
        .iter()
        .any(|line| line.contains("山贼")));
    let after = pages(&client);
    assert!(after.legacy_filters.is_empty());
    assert_eq!(after.filters.len(), 4);
}

#[test]
fn a_monster_grade_can_be_left_alone() {
    // Arrange
    let mut client = synced();
    let before = pages(&client);

    // Act
    edit(
        &mut client,
        Edit::AttackGrade {
            row: 0,
            attack: false,
        },
    );

    // Assert
    assert!(before.attack_grades.iter().all(|row| row.on));
    let after = pages(&client);
    assert_eq!(after.attack_grades[0].label, "白怪");
    let on: Vec<_> = after.attack_grades.iter().map(|row| row.on).collect();
    assert_eq!(on, [false, true, true, true, true]);
    assert!(after.legacy_filters.is_empty());
    edit(&mut client, Edit::AllGrades);
    assert!(pages(&client).attack_grades.iter().all(|row| row.on));
}
