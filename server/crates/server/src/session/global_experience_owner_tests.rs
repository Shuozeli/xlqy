//! The minute script's AddExpToAll in the world (stage 3a): the pass holds
//! every owned character, writes the changed rows together and sends each
//! character its update; no owner is asked for a proposal.

use std::time::Duration;

use xlqy3_shared::models::{PlayerState, S2cMsg};

use super::*;
use crate::world::World;

struct Online {
    world: SharedWorld,
    storage_url: String,
    names: Vec<String>,
}

fn hero(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "global-exp-trial".into(),
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 30,
            exp: 1_000,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

/// Two stored characters, both online; the world knows their revisions, as
/// their owners record them at every handler.
async fn online() -> Online {
    let world = crate::world::share(World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    ));
    let storage_dir =
        std::env::temp_dir().join(format!("xlqy3-global-exp-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&storage_dir).unwrap();
    let storage_url = format!("sqlite://{}", storage_dir.join("save.sqlite3").display());
    crate::db::init_schema(&storage_url).unwrap();
    let mut names = Vec::new();
    for (account, name) in [("exp-a", "全服甲"), ("exp-b", "全服乙")] {
        let player = hero(name);
        crate::db::save_player(&storage_url, account, &player).unwrap();
        let revision = crate::db::load_player_record(&storage_url, account, name)
            .unwrap()
            .unwrap()
            .revision;
        register_online_player(&world, account, &player)
            .await
            .unwrap();
        world
            .lease()
            .await
            .storage_revisions
            .insert(name.into(), revision);
        names.push(name.to_owned());
    }
    Online {
        world,
        storage_url,
        names,
    }
}

fn stored_exp(storage_url: &str, account: &str, name: &str) -> i64 {
    crate::db::load_player_record(storage_url, account, name)
        .unwrap()
        .unwrap()
        .player
        .progress
        .exp
}

#[tokio::test]
async fn the_pass_adds_experience_to_every_owned_character() {
    // Arrange
    let Online {
        world,
        storage_url,
        names,
    } = online().await;
    let mut lanes = Vec::new();
    for name in &names {
        lanes.push(
            world
                .lease()
                .await
                .mailboxes
                .messages
                .take_receiver(name)
                .unwrap(),
        );
    }

    // Act
    let taken_part = commit_global_experience_to_all(&world, &storage_url, 100)
        .await
        .unwrap();

    // Assert: rows, copies and revisions moved together; each got an update.
    assert_eq!(taken_part, 2);
    assert_eq!(stored_exp(&storage_url, "exp-a", "全服甲"), 1_100);
    assert_eq!(stored_exp(&storage_url, "exp-b", "全服乙"), 1_100);
    let world_state = world.lease().await;
    for (name, account) in names.iter().zip(["exp-a", "exp-b"]) {
        assert_eq!(world_state.online[name].progress.exp, 1_100);
        let stored = crate::db::load_player_record(&storage_url, account, name)
            .unwrap()
            .unwrap();
        assert_eq!(world_state.storage_revisions[name], stored.revision);
    }
    drop(world_state);
    for mut lane in lanes {
        assert!(matches!(
            lane.try_recv(),
            Ok(S2cMsg::StateUpdate { exp: 1_100, .. })
        ));
    }
}

#[tokio::test]
async fn the_pass_waits_for_an_owner_running_a_handler() {
    // Arrange: one owner is inside a handler, holding its character.
    let Online {
        world,
        storage_url,
        names,
    } = online().await;
    let owner_hold = world_job::storage::acting_for(
        world_job::storage::new_holder(),
        world_job::storage::gate_keys(&world, vec![names[0].clone()]),
    )
    .await;
    let pass = tokio::spawn({
        let (world, storage_url) = (world.clone(), storage_url.clone());
        async move { commit_global_experience_to_all(&world, &storage_url, 100).await }
    });

    // Act
    tokio::time::sleep(Duration::from_millis(100)).await;
    let exp_while_held = world.lease().await.online[&names[1]].progress.exp;
    drop(owner_hold);
    let taken_part = tokio::time::timeout(Duration::from_secs(5), pass)
        .await
        .expect("the pass runs once the handler ends")
        .unwrap()
        .unwrap();

    // Assert: nobody changed while one owner was busy; then everyone did.
    assert_eq!(exp_while_held, 1_000);
    assert_eq!(taken_part, 2);
    assert_eq!(world.lease().await.online[&names[0]].progress.exp, 1_100);
}
