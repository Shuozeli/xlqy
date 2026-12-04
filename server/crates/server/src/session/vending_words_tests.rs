use super::*;
use crate::{passability, world::World};
use std::{collections::HashMap, sync::Arc};

fn world() -> SharedWorld {
    Arc::new(tokio::sync::Mutex::new(World::new(
        HashMap::new(),
        Default::default(),
        passability::PassabilityMap::new(),
        Default::default(),
    )))
}

#[tokio::test]
async fn owner_posts_to_their_own_source_word_history() {
    // Arrange
    let mut owner = PlayerState {
        name: "摊主甲".into(),
        map: "杭州城".into(),
        ..Default::default()
    };
    let target = crate::world::player_entity_id(&owner.name);

    // Act
    let (_, seller_name, words, changed) = execute_vending_words_command(
        &mut owner,
        &world(),
        VendingCommand::PostWord,
        &target,
        0,
        "今日有货",
    )
    .await
    .expect("owner word post");

    // Assert
    assert!(changed);
    assert_eq!(seller_name, "摊主甲");
    assert_eq!(words.len(), 1);
    assert_eq!(words[0].author, "摊主甲");
    assert_eq!(words[0].word, "今日有货");
    assert_eq!(owner.sale_words, words);
}

#[tokio::test]
async fn remote_post_is_delivered_to_the_owner_session_and_echoed_to_the_buyer() {
    // Arrange
    let mut owner = PlayerState {
        name: "摊主甲".into(),
        map: "杭州城".into(),
        ..Default::default()
    };
    let mut buyer = PlayerState {
        name: "买家乙".into(),
        map: "杭州城".into(),
        ..Default::default()
    };
    let target = crate::world::player_entity_id(&owner.name);
    let shared = world();
    let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
    {
        let mut locked = shared.lock().await;
        locked.online.insert(owner.name.clone(), owner.clone());
        locked.mailboxes.vending.attach(owner.name.clone(), sender);
    }
    let owner_world = shared.clone();
    let owner_task = tokio::spawn(async move {
        let event = receiver.recv().await.expect("buyer word event");
        let mut revision = 0;
        let messages = advance_vending_event(
            "owner-account",
            &mut revision,
            &mut owner,
            &owner_world,
            "invalid://unused-vending-word-storage",
            event,
        )
        .await
        .expect("owner applies word");
        (owner, messages)
    });

    // Act
    let (_, seller_name, words, changed) = execute_vending_words_command(
        &mut buyer,
        &shared,
        VendingCommand::PostWord,
        &target,
        0,
        "请留一件",
    )
    .await
    .expect("remote word post");
    let (owner, owner_messages) = owner_task.await.expect("owner task");

    // Assert
    assert!(!changed, "the buyer does not persist the seller row");
    assert_eq!(seller_name, "摊主甲");
    assert_eq!(words, owner.sale_words);
    assert_eq!(words[0].author, "买家乙");
    assert!(matches!(
        owner_messages.as_slice(),
        [S2cMsg::VendingWords { seller_name, words, .. }]
            if seller_name == "摊主甲" && words[0].word == "请留一件"
    ));
}

#[tokio::test]
async fn non_owner_cannot_delete_a_remote_word() {
    // Arrange
    let mut buyer = PlayerState {
        name: "买家乙".into(),
        map: "杭州城".into(),
        ..Default::default()
    };

    // Act
    let error = execute_vending_words_command(
        &mut buyer,
        &world(),
        VendingCommand::DeleteWord,
        "entity/player/摊主甲",
        0,
        "",
    )
    .await
    .expect_err("remote delete must be rejected");

    // Assert
    assert_eq!(error.0, "vending-word-owner-only");
}
