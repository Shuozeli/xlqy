//! The minute script's AddExpToAll in the world: one job changes every owned
//! character, saves the changed rows together and sends each its update.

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
        map: "global-exp-trial".into(),
        level: 30,
        exp: 1_000,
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
    world.save_to(&storage_url);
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
    let taken_part = commit_global_experience_to_all(&world, 100).await.unwrap();
    world.saves_written().await.unwrap();

    // Assert: rows, copies and revisions moved together; each got an update.
    assert_eq!(taken_part, 2);
    assert_eq!(stored_exp(&storage_url, "exp-a", "全服甲"), 1_100);
    assert_eq!(stored_exp(&storage_url, "exp-b", "全服乙"), 1_100);
    let world_state = world.lease().await;
    for (name, account) in names.iter().zip(["exp-a", "exp-b"]) {
        assert_eq!(world_state.online[name].exp, 1_100);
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
