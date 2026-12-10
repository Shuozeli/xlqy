//! A friend change lands in the world (stage 3a): the target's owner is not
//! asked for a proposal; both rows are written in one revision-checked write
//! and the target's friend list goes out on its lane.

use xlqy3_shared::models::PlayerState;

use super::*;
use crate::world::World;

fn world() -> World {
    World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    )
}

fn hero(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "friend-owner-trial".into(),
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 30,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

struct Pair {
    world: SharedWorld,
    storage_url: String,
    actor: PlayerState,
    actor_revision: i64,
    target: PlayerState,
}

/// Two stored characters, both online; the world knows the target's row
/// revision, as its owner records it at every handler.
async fn online_pair() -> Pair {
    let world = crate::world::share(world());
    let storage_dir =
        std::env::temp_dir().join(format!("xlqy3-friend-owner-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&storage_dir).unwrap();
    let storage_url = format!("sqlite://{}", storage_dir.join("save.sqlite3").display());
    crate::db::init_schema(&storage_url).unwrap();
    let actor = hero("好友发起者");
    let target = hero("好友接受者");
    crate::db::save_player(&storage_url, "friend-a", &actor).unwrap();
    crate::db::save_player(&storage_url, "friend-b", &target).unwrap();
    let load = |account: &str, name: &str| {
        crate::db::load_player_record(&storage_url, account, name)
            .unwrap()
            .unwrap()
            .revision
    };
    let (actor_revision, target_revision) = (
        load("friend-a", &actor.name),
        load("friend-b", &target.name),
    );
    register_online_player(&world, "friend-a", &actor)
        .await
        .unwrap();
    register_online_player(&world, "friend-b", &target)
        .await
        .unwrap();
    world
        .lease()
        .await
        .storage_revisions
        .insert(target.name.clone(), target_revision);
    Pair {
        world,
        storage_url,
        actor,
        actor_revision,
        target,
    }
}

#[tokio::test]
async fn a_friend_change_reaches_an_online_target_without_its_owner() {
    // Arrange
    let Pair {
        world,
        storage_url,
        mut actor,
        actor_revision,
        target,
    } = online_pair().await;
    let mut lists = world
        .lease()
        .await
        .mailboxes
        .friend_list
        .take_receiver(&target.name)
        .unwrap();
    let mut revision = actor_revision;

    // Act
    let applied = world_job::storage::acting_for(
        world_job::storage::new_holder(),
        commit_friend_mutation(
            "friend-a",
            &mut revision,
            &mut actor,
            &world,
            &storage_url,
            &target.name,
            true,
        ),
    )
    .await
    .unwrap();

    // Assert: both copies and both rows list each other, revisions moved.
    assert!(applied);
    assert_eq!(actor.relations.friends, [target.name.clone()]);
    let stored = |account: &str, name: &str| {
        crate::db::load_player_record(&storage_url, account, name)
            .unwrap()
            .unwrap()
    };
    let (stored_actor, stored_target) = (
        stored("friend-a", &actor.name),
        stored("friend-b", &target.name),
    );
    assert_eq!(stored_actor.player.relations.friends, [target.name.clone()]);
    assert_eq!(stored_target.player.relations.friends, [actor.name.clone()]);
    assert_eq!(revision, stored_actor.revision);
    let world = world.lease().await;
    assert_eq!(
        world.online[&target.name].relations.friends,
        [actor.name.clone()]
    );
    assert_eq!(
        world.storage_revisions.get(&target.name).copied(),
        Some(stored_target.revision)
    );
    let list = lists
        .try_recv()
        .expect("the target's friend list is posted");
    assert_eq!(list.friends.len(), 1);
    assert_eq!(list.friends[0].name, actor.name);
}

#[tokio::test]
async fn a_friend_change_waits_while_the_target_s_owner_runs_a_handler() {
    // Arrange: the target's owner is inside a handler, holding its key.
    let Pair {
        world,
        storage_url,
        mut actor,
        actor_revision,
        target,
    } = online_pair().await;
    let owner_hold = world_job::storage::acting_for(
        world_job::storage::new_holder(),
        world_job::storage::gate_keys(&world, vec![target.name.clone()]),
    )
    .await;
    let actor_name = actor.name.clone();
    let change = tokio::spawn({
        let (world, storage_url, target_name) =
            (world.clone(), storage_url.clone(), target.name.clone());
        async move {
            let mut revision = actor_revision;
            world_job::storage::acting_for(
                world_job::storage::new_holder(),
                commit_friend_mutation(
                    "friend-a",
                    &mut revision,
                    &mut actor,
                    &world,
                    &storage_url,
                    &target_name,
                    true,
                ),
            )
            .await
        }
    });

    // Act
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let while_held = world.lease().await.online[&target.name]
        .relations
        .friends
        .clone();
    drop(owner_hold);
    let applied = tokio::time::timeout(std::time::Duration::from_secs(5), change)
        .await
        .expect("the change runs once the handler ends")
        .unwrap()
        .unwrap();

    // Assert
    assert!(while_held.is_empty());
    assert!(applied);
    assert_eq!(
        world.lease().await.online[&target.name].relations.friends,
        [actor_name]
    );
}
