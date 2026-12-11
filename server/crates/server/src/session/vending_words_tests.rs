use super::*;
use crate::{passability, world::World};
use std::collections::HashMap;

fn world() -> SharedWorld {
    crate::world::share(World::new(
        HashMap::new(),
        Default::default(),
        passability::PassabilityMap::new(),
        Default::default(),
    ))
}

#[tokio::test]
async fn owner_posts_to_their_own_source_word_history() {
    // Arrange
    let mut owner = PlayerState {
        name: "摊主甲".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "杭州城".into(),
            ..Default::default()
        },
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
    assert_eq!(owner.vending.sale_words, words);
}

/// A seller online under an owner, with a known row revision, and a buyer on
/// the same map; returns the seller's message lane.
async fn stall(
    shared: &SharedWorld,
    owner: &PlayerState,
) -> tokio::sync::mpsc::UnboundedReceiver<S2cMsg> {
    register_online_player(shared, "owner-account", owner)
        .await
        .unwrap();
    let mut locked = shared.lease().await;
    locked.storage_revisions.insert(owner.name.clone(), 7);
    locked
        .mailboxes
        .messages
        .take_receiver(&owner.name)
        .unwrap()
}

#[tokio::test]
async fn a_remote_post_changes_the_seller_in_the_world_and_tells_its_client() {
    // Arrange
    let owner = PlayerState {
        name: "摊主甲".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "杭州城".into(),
            ..Default::default()
        },
        ..Default::default()
    };
    let mut buyer = PlayerState {
        name: "买家乙".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "杭州城".into(),
            ..Default::default()
        },
        ..Default::default()
    };
    let target = crate::world::player_entity_id(&owner.name);
    let shared = world();
    let mut seller_messages = stall(&shared, &owner).await;

    // Act
    let result = world_job::storage::acting_for(world_job::storage::new_holder(), async {
        execute_vending_words_command(
            &mut buyer,
            &shared,
            VendingCommand::PostWord,
            &target,
            0,
            "请留一件",
        )
        .await
    })
    .await;

    // Assert
    let (_, seller_name, words, changed) = result.expect("remote word post");
    assert!(!changed, "the buyer does not persist the seller row");
    assert_eq!(seller_name, "摊主甲");
    assert_eq!(words[0].author, "买家乙");
    assert_eq!(words[0].word, "请留一件");
    let world = shared.lease().await;
    assert_eq!(world.online[&owner.name].vending.sale_words, words);
    assert_eq!(world.storage_revisions.get(&owner.name).copied(), Some(8));
    assert!(
        world.key_holders.is_empty(),
        "the hold on the seller ends with the post"
    );
    drop(world);
    assert!(matches!(
        seller_messages.try_recv(),
        Ok(S2cMsg::VendingWords { ref seller_name, ref words, .. })
            if seller_name == "摊主甲" && words[0].word == "请留一件"
    ));
}

#[tokio::test]
async fn a_remote_view_reads_the_seller_in_the_world() {
    // Arrange
    let mut owner = PlayerState {
        name: "摊主甲".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "杭州城".into(),
            ..Default::default()
        },
        ..Default::default()
    };
    crate::vending::post_word(&mut owner, "摊主甲", "今日有货").unwrap();
    let mut buyer = PlayerState {
        name: "买家乙".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "杭州城".into(),
            ..Default::default()
        },
        ..Default::default()
    };
    let target = crate::world::player_entity_id(&owner.name);
    let shared = world();
    let mut seller_messages = stall(&shared, &owner).await;

    // Act
    let result = execute_vending_words_command(
        &mut buyer,
        &shared,
        VendingCommand::ViewWords,
        &target,
        0,
        "",
    )
    .await;

    // Assert
    let (_, seller_name, words, changed) = result.expect("remote word view");
    assert!(!changed);
    assert_eq!(seller_name, "摊主甲");
    assert_eq!(words, owner.vending.sale_words);
    assert!(
        seller_messages.try_recv().is_err(),
        "a view changes nothing"
    );
}

#[tokio::test]
async fn non_owner_cannot_delete_a_remote_word() {
    // Arrange
    let mut buyer = PlayerState {
        name: "买家乙".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "杭州城".into(),
            ..Default::default()
        },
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
