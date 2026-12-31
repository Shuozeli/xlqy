//! A rename updates partner, master and apprentice through the world (stage
//! 3a): the actor holds them, writes all rows together and tells their
//! clients on their message lanes; their owners are not asked.

use xlqy3_shared::models::{PlayerState, S2cMsg};

use super::*;
use crate::world::World;

fn hero(name: &str, partner: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        partner: partner.into(),
        map: "rename-owner-trial".into(),
        level: 30,
        ..PlayerState::default()
    }
}

#[tokio::test]
async fn a_rename_reaches_the_online_partner_without_its_owner() {
    // Arrange: a married pair, stored and online, and the apprentice too;
    // the world knows the rows of the others.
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
    world.save_to(&storage_url);
    let actor = PlayerState {
        prentice: "徒弟".into(),
        ..hero("改名前", "伴侣")
    };
    let pupil = PlayerState {
        master: "改名前".into(),
        ..hero("徒弟", "")
    };
    let partner = hero("伴侣", "改名前");
    crate::db::save_player(&storage_url, "rename-a", &actor).unwrap();
    crate::db::save_player(&storage_url, "rename-b", &partner).unwrap();
    crate::db::save_player(&storage_url, "rename-c", &pupil).unwrap();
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
    for (account, other) in [("rename-b", &partner), ("rename-c", &pupil)] {
        register_online_player(&world, account, other)
            .await
            .unwrap();
        world
            .lease()
            .await
            .storage_revisions
            .insert(other.name.clone(), revision_of(account, &other.name));
    }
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
    let result = world_job::turn::in_one_go("the change", async {
        let prepared = prepare_identity_rename(&actor, &renamed.name, &world)
            .await
            .unwrap();
        assert!(prepared.is_some(), "the online partner is planned");
        commit_identity_rename(
            &world,
            "rename-a",
            &mut revision,
            &actor.name,
            &renamed,
            prepared,
        )
        .await;
        Ok::<_, anyhow::Error>(())
    })
    .await;

    // Assert
    result.unwrap();
    world.saves_written().await.unwrap();
    let stored_partner = crate::db::load_player_record(&storage_url, "rename-b", &partner.name)
        .unwrap()
        .unwrap();
    assert_eq!(stored_partner.player.partner, "改名后");
    let stored_pupil = crate::db::load_player_record(&storage_url, "rename-c", &pupil.name)
        .unwrap()
        .unwrap();
    assert_eq!(stored_pupil.player.master, "改名后");
    let world = world.lease().await;
    assert_eq!(world.online[&partner.name].partner, "改名后");
    assert_eq!(world.online[&pupil.name].master, "改名后");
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
