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
        map: "friend-owner-trial".into(),
        level: 30,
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
    world.save_to(&storage_url);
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
    let applied = world_job::turn::in_one_go(
        "the change",
        commit_friend_mutation(
            "friend-a",
            &mut revision,
            &mut actor,
            &world,
            &target.name,
            true,
        ),
    )
    .await
    .unwrap();

    world.saves_written().await.unwrap();

    // Assert: both copies and both rows list each other, revisions moved.
    assert!(applied);
    assert_eq!(actor.friends, [target.name.clone()]);
    let stored = |account: &str, name: &str| {
        crate::db::load_player_record(&storage_url, account, name)
            .unwrap()
            .unwrap()
    };
    let (stored_actor, stored_target) = (
        stored("friend-a", &actor.name),
        stored("friend-b", &target.name),
    );
    assert_eq!(stored_actor.player.friends, [target.name.clone()]);
    assert_eq!(stored_target.player.friends, [actor.name.clone()]);
    assert_eq!(revision, stored_actor.revision);
    let world = world.lease().await;
    assert_eq!(world.online[&target.name].friends, [actor.name.clone()]);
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
