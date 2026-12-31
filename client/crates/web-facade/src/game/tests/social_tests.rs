use xlqy_app::{ClientCommand, DialogueResponseKind};
use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::*;
use crate::game::DialogueAction;
use crate::testing::{assistant_snapshot, chat, dialogue_node, item_receipt_chat};
use crate::GameEvent;

#[test]
fn dialogue_choices_are_numbered_and_answered_by_id() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.on_message(&dialogue_node(&[("buy", "买东西"), ("bye", "告辞")]));

    // Act
    game(
        &mut client,
        GameEvent::Dialogue(DialogueAction::Say { index: 1 }),
    );
    let frames = drain(&mut client);

    // Assert
    let view = crate::projection::project_app(&client).play.unwrap();
    let dialogue = view.dialogue.expect("dialogue");
    assert_eq!(dialogue.speaker, "药店老板");
    assert_eq!(dialogue.choices.len(), 2);
    assert_eq!(
        frames,
        [xlqy_wire::encode_client_command(
            &ClientCommand::DialogueResponse {
                interaction_id: "talk-1".into(),
                node_id: "node-1".into(),
                kind: DialogueResponseKind::Choose,
                choice_id: "bye".into(),
                input_value: String::new(),
            }
        )]
    );
}

#[test]
fn replying_without_a_dialogue_fails_closed() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    game(&mut client, GameEvent::Dialogue(DialogueAction::Close));

    // Assert
    assert!(drain(&mut client).is_empty());
    assert_eq!(notices(&client), ["对话已经结束"]);
}

#[test]
fn assistant_start_and_stop_use_the_server_revisions() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.on_message(&assistant_snapshot(false));

    // Act
    game(&mut client, GameEvent::AssistantStart);
    let start = drain(&mut client);
    client.on_message(&assistant_snapshot(true));
    game(&mut client, GameEvent::AssistantStop);
    let stop = drain(&mut client);

    // Assert
    assert_eq!(start, [xlqy_wire::encode_assistant_start(1, 3, 2)]);
    assert_eq!(stop, [xlqy_wire::encode_assistant_stop(2, 7, 3)]);
    let view = crate::projection::project_app(&client)
        .play
        .unwrap()
        .assistant;
    assert!(view.running && view.synchronized);
    assert_eq!(view.status, "寻找目标");
}

#[test]
fn assistant_start_after_a_saved_config_names_the_new_revision() {
    // Arrange: the snapshot says config revision 2, then a save confirms 3.
    let mut client = in_world(&[], &[]);
    client.on_message(&assistant_snapshot(false));
    client.on_message(&crate::testing::assistant_config_changed(3));

    // Act
    game(&mut client, GameEvent::AssistantStart);
    let start = drain(&mut client);

    // Assert: not the stale revision 2 (the server answers stale-revision).
    assert_eq!(start, [xlqy_wire::encode_assistant_start(1, 3, 3)]);
}

#[test]
fn assistant_controls_wait_for_the_server_state() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    game(&mut client, GameEvent::AssistantStart);

    // Assert
    assert!(drain(&mut client).is_empty());
    let view = crate::projection::project_app(&client)
        .play
        .unwrap()
        .assistant;
    assert!(!view.synchronized);
}

#[test]
fn chat_is_sent_typed_and_received_lines_are_labelled() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.on_message(&chat(p::Channel::World, "路人", "你好"));
    client.on_message(&chat(p::Channel::System, "", "你获得了金创药"));

    // Act
    game(
        &mut client,
        GameEvent::Chat {
            channel: 0,
            text: " 大家好 ".into(),
            to: String::new(),
        },
    );
    game(
        &mut client,
        GameEvent::Chat {
            channel: 5,
            text: "在吗".into(),
            to: " ".into(),
        },
    );
    let frames = drain(&mut client);

    // Assert
    assert_eq!(
        frames,
        [xlqy_wire::encode_client_command(&ClientCommand::Chat {
            channel: 0,
            text: "大家好".into(),
            to: String::new(),
            show: String::new(),
        })]
    );
    assert_eq!(notices(&client), ["没有私聊对象"]);
    let lines = crate::projection::project_app(&client).play.unwrap().chat;
    assert_eq!(lines, ["【公】路人：你好", "【系】你获得了金创药"]);
}

#[test]
fn chat_text_is_cut_to_the_source_78_byte_input_limit() {
    // Arrange: 40 hanzi are 80 GBK bytes.
    let mut client = in_world(&[], &[]);

    // Act
    game(
        &mut client,
        GameEvent::Chat {
            channel: 0,
            text: "好".repeat(40),
            to: String::new(),
        },
    );
    let frames = drain(&mut client);

    // Assert
    assert_eq!(
        frames,
        [xlqy_wire::encode_client_command(&ClientCommand::Chat {
            channel: 0,
            text: "好".repeat(39),
            to: String::new(),
            show: String::new(),
        })]
    );
}

#[test]
fn received_item_lines_show_in_the_phone_system_chat() {
    // Arrange: 采集 reward → RecvSpcGetItem (GameClient GameMain.cpp:2347-2352).
    let mut client = in_world(&[], &[]);

    // Act
    client.on_message(&item_receipt_chat("你得到了铁矿石，数量：1"));

    // Assert
    let lines = crate::projection::project_app(&client).play.unwrap().chat;
    assert_eq!(lines, ["【系】你得到了铁矿石，数量：1"]);
}
