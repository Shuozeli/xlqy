//! GiveItemToAll through the world (stage 3a): the actor's command holds the
//! recipients, plans their grants in one job, writes their rows with its own
//! and sends each recipient its inventory update; no owner is asked.

use std::path::Path;

use xlqy3_shared::models::{PlayerState, S2cMsg};

use super::*;
use crate::task_ir::{
    TaskGlobalItemGrant, TaskGlobalItemIntent, TaskGlobalItemOwnerScope, TaskGlobalItemRecipient,
};
use crate::world::World;

fn hero(name: &str) -> PlayerState {
    let mut player = PlayerState {
        name: name.into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "global-item-trial".into(),
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 30,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    player.inventory.bag = vec![None; 200];
    player
}

fn intent(actor: &str, recipient: &str) -> TaskGlobalItemIntent {
    TaskGlobalItemIntent {
        recipients: vec![TaskGlobalItemRecipient {
            name: recipient.into(),
            receive: true,
            connected: true,
        }],
        grant: TaskGlobalItemGrant {
            name: "金创药".into(),
            quantity: 1,
            bound: false,
            cash_shop: false,
            expires_at_day: 0,
        },
        actor_name: actor.into(),
        actor_audit: None,
        owner_scope: TaskGlobalItemOwnerScope::AcceptedConnections,
    }
}

#[tokio::test]
async fn a_recipient_gets_the_item_without_its_owner() {
    // Arrange: the actor and a recipient, stored and online; the world knows
    // the recipient's row revision.
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().items = crate::items::ItemCatalogue::load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"),
    )
    .unwrap();
    let world = crate::world::share(world);
    let storage_dir =
        std::env::temp_dir().join(format!("xlqy3-global-item-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&storage_dir).unwrap();
    let storage_url = format!("sqlite://{}", storage_dir.join("save.sqlite3").display());
    crate::db::init_schema(&storage_url).unwrap();
    let (actor, recipient) = (hero("发物品者"), hero("收物品者"));
    crate::db::save_player(&storage_url, "item-a", &actor).unwrap();
    crate::db::save_player(&storage_url, "item-b", &recipient).unwrap();
    let revision_of = |account: &str, name: &str| {
        crate::db::load_player_record(&storage_url, account, name)
            .unwrap()
            .unwrap()
            .revision
    };
    let mut actor_revision = revision_of("item-a", &actor.name);
    register_online_player(&world, "item-a", &actor)
        .await
        .unwrap();
    register_online_player(&world, "item-b", &recipient)
        .await
        .unwrap();
    let mut recipient_lane = {
        let mut world = world.lease().await;
        world.storage_revisions.insert(
            recipient.name.clone(),
            revision_of("item-b", &recipient.name),
        );
        world
            .mailboxes
            .messages
            .take_receiver(&recipient.name)
            .unwrap()
    };

    // Act
    let result = world_job::storage::acting_for(world_job::storage::new_holder(), async {
        let prepared =
            prepare_global_item_intents(&actor, &world, &[intent(&actor.name, &recipient.name)])
                .await
                .unwrap();
        assert_eq!(prepared.len(), 1);
        let (result, hold) = commit_global_item_proposals(
            &world,
            "item-a",
            &mut actor_revision,
            &actor,
            false,
            &storage_url,
            prepared,
        )
        .await;
        drop(hold);
        result
    })
    .await;

    // Assert: the row, the copy and the revision have the item; the
    // recipient's client gets the update.
    result.unwrap();
    let holds_item = |player: &PlayerState| {
        player
            .inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.name == "金创药")
    };
    let stored = crate::db::load_player_record(&storage_url, "item-b", &recipient.name)
        .unwrap()
        .unwrap();
    assert!(holds_item(&stored.player));
    let world = world.lease().await;
    assert!(holds_item(&world.online[&recipient.name]));
    assert_eq!(world.storage_revisions[&recipient.name], stored.revision);
    assert!(matches!(
        recipient_lane.try_recv(),
        Ok(S2cMsg::Inventory { .. })
    ));
}
