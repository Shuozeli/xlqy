use super::{dialogue_response, ClientCommand, CommandError, DialogueResponseKind};
use xlqy_core::{Convo, DialogueChoice, DialogueNodeKind};

fn node(kind: DialogueNodeKind, choices: &[&str]) -> Convo {
    Convo {
        interaction_id: "talk-1".into(),
        node_id: "node-2".into(),
        kind,
        requires_response: true,
        choices: choices
            .iter()
            .map(|id| DialogueChoice {
                id: (*id).into(),
                label: format!("选项{id}"),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn say_on_a_choice_node_chooses_the_indexed_choice() {
    // Arrange
    let convo = node(DialogueNodeKind::Choice, &["a", "b"]);

    // Act
    let command = dialogue_response(Some(&convo), "say", "", 1);

    // Assert
    assert_eq!(
        command,
        Ok(ClientCommand::DialogueResponse {
            interaction_id: "talk-1".into(),
            node_id: "node-2".into(),
            kind: DialogueResponseKind::Choose,
            choice_id: "b".into(),
            input_value: String::new(),
        })
    );
}

#[test]
fn endtalk_on_a_line_continues_like_clicking_the_talk_panel() {
    // Arrange
    let convo = node(DialogueNodeKind::Line, &[]);

    // Act
    let replies = (
        dialogue_response(Some(&convo), "say", "", 0),
        dialogue_response(Some(&convo), "endtalk", "", 0),
    );

    // Assert
    let continue_reply = Ok(ClientCommand::DialogueResponse {
        interaction_id: "talk-1".into(),
        node_id: "node-2".into(),
        kind: DialogueResponseKind::Continue,
        choice_id: String::new(),
        input_value: String::new(),
    });
    assert_eq!(replies.0, continue_reply);
    assert_eq!(replies.1, continue_reply);
}

#[test]
fn endtalk_on_a_choice_still_sends_close() {
    // Arrange
    let convo = node(DialogueNodeKind::Choice, &["a"]);

    // Act
    let reply = dialogue_response(Some(&convo), "endtalk", "", 0);

    // Assert
    assert!(matches!(
        reply,
        Ok(ClientCommand::DialogueResponse {
            kind: DialogueResponseKind::Close,
            ..
        })
    ));
}

#[test]
fn endtalk_on_a_cancellable_table_or_input_cancels_it() {
    // Arrange
    let mut table = node(DialogueNodeKind::ChoiceTable, &["help", "task"]);
    table.allow_cancel = true;
    let mut input = node(DialogueNodeKind::Input, &[]);
    input.allow_cancel = true;

    // Act
    let replies = [
        dialogue_response(Some(&table), "endtalk", "", 0),
        dialogue_response(Some(&input), "endtalk", "", 0),
    ];

    // Assert: the server's table and input capabilities refuse a generic Close.
    for reply in replies {
        assert_eq!(
            reply,
            Ok(ClientCommand::DialogueResponse {
                interaction_id: "talk-1".into(),
                node_id: "node-2".into(),
                kind: DialogueResponseKind::Cancel,
                choice_id: String::new(),
                input_value: String::new(),
            })
        );
    }
}

#[test]
fn endtalk_on_a_table_without_cancel_still_sends_close() {
    // Arrange
    let table = node(DialogueNodeKind::ChoiceTable, &["help"]);

    // Act
    let reply = dialogue_response(Some(&table), "endtalk", "", 0);

    // Assert
    assert!(matches!(
        reply,
        Ok(ClientCommand::DialogueResponse {
            kind: DialogueResponseKind::Close,
            ..
        })
    ));
}

#[test]
fn input_is_only_accepted_by_an_input_node() {
    // Arrange
    let input = node(DialogueNodeKind::Input, &[]);
    let line = node(DialogueNodeKind::Line, &[]);

    // Act
    let accepted = dialogue_response(Some(&input), "dialogue-input", "张三", 0);
    let refused = dialogue_response(Some(&line), "dialogue-input", "张三", 0);

    // Assert
    assert!(matches!(
        accepted,
        Ok(ClientCommand::DialogueResponse { kind: DialogueResponseKind::SubmitInput, ref input_value, .. })
            if input_value == "张三"
    ));
    assert!(matches!(refused, Err(CommandError::InvalidArgument { .. })));
}

#[test]
fn a_missing_choice_or_a_node_without_reply_fails_closed() {
    // Arrange
    let choices = node(DialogueNodeKind::Choice, &["a"]);
    let mut finished = node(DialogueNodeKind::End, &[]);
    finished.requires_response = false;

    // Act
    let missing = dialogue_response(Some(&choices), "say", "", 5);
    let closed = dialogue_response(Some(&finished), "say", "", 0);
    let cancel = dialogue_response(Some(&choices), "dialogue-cancel", "", 0);

    // Assert
    assert_eq!(
        missing,
        Err(CommandError::InvalidIndex {
            verb: "say".into(),
            value: 5
        })
    );
    assert!(matches!(closed, Err(CommandError::InvalidArgument { .. })));
    assert!(matches!(cancel, Err(CommandError::InvalidArgument { .. })));
}
