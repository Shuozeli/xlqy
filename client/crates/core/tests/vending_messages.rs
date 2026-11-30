use xlqy_core::{
    build_view, reduce, ChatChannel, ServerAction, UiEvent, UiModel, VendingCommand, VendingWord,
    VendingWordsSnap, WindowId, WorldSnapshot,
};

#[test]
fn requesting_words_opens_the_source_window_and_sends_the_target_identity() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    let actions = reduce(
        &mut model,
        UiEvent::VendingMessagesRequested {
            seller_id: "entity/player/摊主甲".into(),
        },
    );

    // Assert
    assert!(model.is_open(WindowId::VendingMessages));
    assert_eq!(
        actions,
        vec![ServerAction::Vending {
            command: VendingCommand::ViewWords,
            target_id: "entity/player/摊主甲".into(),
            slot: 0,
            unit_price: 0,
            advertisement: String::new(),
        }]
    );
}

#[test]
fn source_word_draft_is_gbk_byte_bounded_before_posting() {
    // Arrange
    let mut model = UiModel::default();
    reduce(
        &mut model,
        UiEvent::VendingWordDraftChanged(format!("{}\n", "仙".repeat(31))),
    );

    // Act
    let actions = reduce(
        &mut model,
        UiEvent::VendingWordPostRequested {
            seller_id: "entity/player/摊主甲".into(),
        },
    );

    // Assert
    assert_eq!(model.vending_word_draft, "");
    assert_eq!(
        actions,
        vec![ServerAction::Vending {
            command: VendingCommand::PostWord,
            target_id: "entity/player/摊主甲".into(),
            slot: 0,
            unit_price: 0,
            advertisement: "仙".repeat(14),
        }]
    );
}

#[test]
fn selecting_a_word_sets_the_private_chat_recipient() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    let actions = reduce(
        &mut model,
        UiEvent::VendingWordSelected {
            index: 3,
            author: "留言人乙".into(),
        },
    );

    // Assert
    assert!(actions.is_empty());
    assert_eq!(model.vending_word_selected, 3);
    assert_eq!(model.chat_target, "留言人乙");
    assert_eq!(model.chat_channel, ChatChannel::Private);
}

#[test]
fn messages_projection_marks_only_the_stall_owner_as_owner() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::VendingMessages));
    let mut world = WorldSnapshot::default();
    world.char.name = "摊主甲".into();
    world.vending_words = Some(VendingWordsSnap {
        seller_id: "entity/player/摊主甲".into(),
        seller_name: "摊主甲".into(),
        words: vec![VendingWord {
            author: "留言人乙".into(),
            word: "还有货吗".into(),
        }],
    });

    // Act
    let messages = build_view(&model, &world)
        .vending_messages
        .expect("open source message window");

    // Assert
    assert!(messages.owner);
    assert_eq!(messages.viewer_name, "摊主甲");
    assert_eq!(messages.words[0].word, "还有货吗");
}

#[test]
fn owner_delete_uses_the_selected_protocol_index() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    let actions = reduce(
        &mut model,
        UiEvent::VendingWordDeleteRequested {
            seller_id: "entity/player/摊主甲".into(),
            index: 7,
        },
    );

    // Assert
    assert_eq!(
        actions,
        vec![ServerAction::Vending {
            command: VendingCommand::DeleteWord,
            target_id: "entity/player/摊主甲".into(),
            slot: 7,
            unit_price: 0,
            advertisement: String::new(),
        }]
    );
}
