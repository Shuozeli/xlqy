//! A rename updates the partner through the world (stage 3a): the actor
//! holds the partner, writes both rows together and tells the partner's
//! client on its message lane; the partner's owner is not asked.

use xlqy3_shared::models::{PlayerState, S2cMsg};

use super::*;
use crate::world::World;

fn hero(name: &str, partner: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        relations: xlqy3_shared::models::PlayerRelations {
            partner: partner.into(),
            ..Default::default()
        },
        location: xlqy3_shared::models::PlayerLocation {
            map: "rename-owner-trial".into(),
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 30,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

#[tokio::test]
async fn a_rename_reaches_the_online_partner_without_its_owner() {
    // Arrange: a married pair, stored and online; the world knows the
    // partner's row revision.
    let world = crate::world::share(World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    ));
    let storage_dir =
        std::env::temp_dir().join(format!("xlqy3-rename-owner-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&storage_dir).unwrap();
    let storage_url = format!("sqlite://{}", storage_dir.join("save.sqlite3").display());
    crate::db::init_schema(&storage_url).unwrap();
    let actor = hero("改名前", "伴侣");
    let partner = hero("伴侣", "改名前");
    crate::db::save_player(&storage_url, "rename-a", &actor).unwrap();
    crate::db::save_player(&storage_url, "rename-b", &partner).unwrap();
    let revision_of = |account: &str, name: &str| {
        crate::db::load_player_record(&storage_url, account, name)
            .unwrap()
            .unwrap()
            .revision
    };
    let mut revision = revision_of("rename-a", &actor.name);
    register_online_player(&world, "rename-a", &actor)
        .await
        .unwrap();
    register_online_player(&world, "rename-b", &partner)
        .await
        .unwrap();
    world
        .lease()
        .await
        .storage_revisions
        .insert(partner.name.clone(), revision_of("rename-b", &partner.name));
    let mut partner_messages = world
        .lease()
        .await
        .mailboxes
        .messages
        .take_receiver(&partner.name)
        .unwrap();
    let mut renamed = actor.clone();
    renamed.name = "改名后".into();

    // Act
    let result = world_job::storage::acting_for(world_job::storage::new_holder(), async {
        let prepared = prepare_identity_rename(&actor, &renamed.name, &world)
            .await
            .unwrap();
        assert!(prepared.is_some(), "the online partner is planned");
        let (result, hold) = commit_identity_rename(
            &world,
            "rename-a",
            &mut revision,
            &actor.name,
            &renamed,
            &storage_url,
            prepared,
        )
        .await;
        drop(hold);
        result
    })
    .await;

    // Assert
    result.unwrap();
    let stored_partner = crate::db::load_player_record(&storage_url, "rename-b", &partner.name)
        .unwrap()
        .unwrap();
    assert_eq!(stored_partner.player.relations.partner, "改名后");
    let world = world.lease().await;
    assert_eq!(world.online[&partner.name].relations.partner, "改名后");
    assert_eq!(
        world.storage_revisions.get(&partner.name).copied(),
        Some(stored_partner.revision)
    );
    assert!(matches!(
        partner_messages.try_recv(),
        Ok(S2cMsg::PlayerRenamed { ref old_name, ref new_name, self_renamed: false })
            if old_name == "改名前" && new_name == "改名后"
    ));
}
