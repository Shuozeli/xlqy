//! A takeover parks the character for the newer login (stage 3a): selecting
//! it again rebinds the live character instead of loading the stored row;
//! choosing another character, or not coming back in time, saves and
//! releases it.

use std::time::{Duration, Instant};

use xlqy3_shared::models::{ClientKind, PlayerState};

use super::*;
use crate::world::World;

const ACCOUNT: &str = "rebind-account";

struct Parked {
    world: SharedWorld,
    storage_url: String,
    stored: PlayerState,
    revision: i64,
}

fn hero(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "rebind-trial".into(),
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 30,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

/// A stored character whose session was taken over: parked until `until`,
/// with a live change (level 31) that was never saved.
async fn parked(until: Instant) -> Parked {
    let world = crate::world::share(World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    ));
    let storage_dir =
        std::env::temp_dir().join(format!("xlqy3-takeover-rebind-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&storage_dir).unwrap();
    let storage_url = format!("sqlite://{}", storage_dir.join("save.sqlite3").display());
    crate::db::init_schema(&storage_url).unwrap();
    let stored = hero("顶号角色");
    crate::db::save_player(&storage_url, ACCOUNT, &stored).unwrap();
    let revision = crate::db::load_player_record(&storage_url, ACCOUNT, &stored.name)
        .unwrap()
        .unwrap()
        .revision;
    let token = register_online_player(&world, ACCOUNT, &stored)
        .await
        .unwrap();
    let (combat, remote_recall) = {
        let mut world = world.lease().await;
        world.online.get_mut(&stored.name).unwrap().progress.level = 31;
        (
            world.mailboxes.combat.take_receiver(&stored.name).unwrap(),
            world
                .mailboxes
                .remote_recall
                .take_receiver(&stored.name)
                .unwrap(),
        )
    };
    transition_connected_to_managed(
        &world,
        &storage_url,
        ACCOUNT,
        stored.clone(),
        revision,
        &token,
        combat,
        remote_recall,
        Some(until),
    )
    .await
    .unwrap();
    Parked {
        world,
        storage_url,
        stored,
        revision,
    }
}

async fn wait_until_released(world: &SharedWorld, name: &str) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while world.lease().await.online.contains_key(name) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the parked character is released");
}

fn stored_level(storage_url: &str, name: &str) -> u8 {
    crate::db::load_player_record(storage_url, ACCOUNT, name)
        .unwrap()
        .unwrap()
        .player
        .progress
        .level
}

#[tokio::test]
async fn selecting_the_parked_character_again_rebinds_its_live_state() {
    // Arrange
    let Parked {
        world,
        storage_url,
        stored,
        revision,
    } = parked(Instant::now() + Duration::from_secs(60)).await;

    // Act: the newer login selects it with the stored row in hand.
    let ownership = admit_character_session(
        &world,
        &storage_url,
        ACCOUNT,
        stored.clone(),
        revision,
        Instant::now(),
        ClientKind::Web,
    )
    .await
    .unwrap();

    // Assert: the live character, not the stored row; it has a session again.
    assert_eq!(ownership.player.progress.level, 31);
    let world = world.lease().await;
    assert!(!world.owners.parked.contains_key(&stored.name));
    assert!(world.owners.linked.contains_key(&stored.name));
    assert_eq!(stored_level(&storage_url, &stored.name), 30);
}

#[tokio::test]
async fn choosing_another_character_saves_and_releases_the_parked_one() {
    // Arrange
    let Parked {
        world,
        storage_url,
        stored,
        ..
    } = parked(Instant::now() + Duration::from_secs(60)).await;

    // Act
    release_detached_characters(&world, ACCOUNT, "另一个角色").await;

    // Assert
    wait_until_released(&world, &stored.name).await;
    assert!(!world.lease().await.owners.parked.contains_key(&stored.name));
    assert_eq!(stored_level(&storage_url, &stored.name), 31);
}

#[tokio::test]
async fn a_parked_character_nobody_takes_back_is_saved_and_released() {
    // Arrange: the grace is already over.
    let Parked {
        world,
        storage_url,
        stored,
        ..
    } = parked(Instant::now()).await;

    // Act
    wait_until_released(&world, &stored.name).await;

    // Assert
    assert!(!world.lease().await.owners.parked.contains_key(&stored.name));
    assert_eq!(stored_level(&storage_url, &stored.name), 31);
}
