use xlqy_app::{ClientCommand, DialogueResponseKind};
use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::*;
use crate::game::DialogueAction;
use crate::testing::{dialogue_frame, dialogue_node};
use crate::GameEvent;

fn dialogue_shown(client: &WebClient) -> bool {
    crate::projection::project_app(client)
        .play
        .unwrap()
        .dialogue
        .is_some()
}

#[test]
fn ending_a_text_line_continues_it_and_the_end_node_closes_it() {
    // Arrange: 酒楼伙计's greeting is a single source Talk line.
    let mut client = in_world(&[], &[]);
    client.on_message(&dialogue_node(&[]));

    // Act
    game(&mut client, GameEvent::Dialogue(DialogueAction::Close));
    let frames = drain(&mut client);
    client.on_message(&dialogue_frame(p::DialogueNodeKind::End, false, &[]));

    // Assert
    assert_eq!(
        frames,
        [xlqy_wire::encode_client_command(
            &ClientCommand::DialogueResponse {
                interaction_id: "talk-1".into(),
                node_id: "node-1".into(),
                kind: DialogueResponseKind::Continue,
                choice_id: String::new(),
                input_value: String::new(),
            }
        )]
    );
    assert!(!dialogue_shown(&client));
    assert!(notices(&client).is_empty());
}

#[test]
fn ending_informational_text_closes_it_locally() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.on_message(&dialogue_frame(p::DialogueNodeKind::Line, false, &[]));
    let before = client.revision();

    // Act
    game(&mut client, GameEvent::Dialogue(DialogueAction::Close));

    // Assert
    assert!(drain(&mut client).is_empty());
    assert!(!dialogue_shown(&client));
    assert_ne!(client.revision(), before);
}

#[test]
fn a_dialogue_awaiting_a_reply_stays_until_the_server_answers() {
    // Arrange
    let mut client = in_world(&[], &[]);
    client.on_message(&dialogue_node(&[("buy", "买东西")]));

    // Act
    game(&mut client, GameEvent::Dialogue(DialogueAction::Close));

    // Assert
    assert_eq!(drain(&mut client).len(), 1);
    assert!(dialogue_shown(&client));
}
