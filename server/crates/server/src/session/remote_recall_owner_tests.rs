//! A remote recall moves the target through the world (stages 3a and 3c):
//! the actor holds the target, checks and plans it in the world, writes both
//! rows together, then moves the target's copy, revision and view and tells
//! its client on its message lane; the target's owner is not asked.

use xlqy3_shared::models::{PlayerState, S2cMsg};

use super::*;
use crate::world::{MapInstance, World};

const FROM: &str = "召回原图";
const TO: &str = "召回目的图";

fn hero(name: &str, map: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: map.into(),
            x: 40,
            y: 60,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 30,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

fn intent(target: &str) -> crate::task_ir::TaskRemoteRecallIntent {
    crate::task_ir::TaskRemoteRecallIntent {
        target_name: target.into(),
        destination_map: TO.into(),
        destination_x: 120,
        destination_y: 140,
        interaction_id: "召回交互".into(),
        unavailable_message: "对方不在线".into(),
        policy: crate::task_ir::TaskRemoteRecallPolicy::NamedPlayer,
    }
}

struct Trial {
    world: SharedWorld,
    storage_url: String,
    actor: PlayerState,
    target: PlayerState,
    revision: i64,
}

/// An actor on the destination map and a target on another map, both stored
/// and online; the world knows the target's row revision.
async fn trial(target_map_pk_mode: u8) -> Trial {
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    for map in [FROM, TO] {
        world.maps.insert(map.into(), MapInstance::new(map.into()));
    }
    world.maps.get_mut(FROM).unwrap().pk_mode = target_map_pk_mode;
    let world = crate::world::share(world);
    let storage_dir =
        std::env::temp_dir().join(format!("xlqy3-recall-owner-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&storage_dir).unwrap();
    let storage_url = format!("sqlite://{}", storage_dir.join("save.sqlite3").display());
    crate::db::init_schema(&storage_url).unwrap();
    let actor = hero("召唤者", TO);
    let target = hero("被召者", FROM);
    crate::db::save_player(&storage_url, "recall-a", &actor).unwrap();
    crate::db::save_player(&storage_url, "recall-b", &target).unwrap();
    let revision_of = |account: &str, name: &str| {
        crate::db::load_player_record(&storage_url, account, name)
            .unwrap()
            .unwrap()
            .revision
    };
    let revision = revision_of("recall-a", &actor.name);
    register_online_player(&world, "recall-a", &actor)
        .await
        .unwrap();
    register_online_player(&world, "recall-b", &target)
        .await
        .unwrap();
    world
        .lease()
        .await
        .storage_revisions
        .insert(target.name.clone(), revision_of("recall-b", &target.name));
    Trial {
        world,
        storage_url,
        actor,
        target,
        revision,
    }
}

async fn recall(trial: &mut Trial, response: &mut Out) -> Result<()> {
    world_job::storage::acting_for(world_job::storage::new_holder(), async {
        let prepared = prepare_remote_recall_intents(
            &trial.actor,
            &trial.world,
            response,
            vec![intent(&trial.target.name)],
        )
        .await?;
        let (result, hold) = commit_remote_recalls(
            &trial.world,
            "recall-a",
            &mut trial.revision,
            &trial.actor,
            false,
            &trial.storage_url,
            prepared,
        )
        .await;
        drop(hold);
        result
    })
    .await
}

#[tokio::test]
async fn a_recall_moves_the_target_and_its_view_without_its_owner() {
    // Arrange
    let mut trial = trial(1).await;
    let mut target_messages = trial
        .world
        .lease()
        .await
        .mailboxes
        .messages
        .take_receiver(&trial.target.name)
        .unwrap();
    let mut response = Out::new();

    // Act
    let result = recall(&mut trial, &mut response).await;

    // Assert
    result.unwrap();
    let stored = crate::db::load_player_record(&trial.storage_url, "recall-b", &trial.target.name)
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            stored.player.location.map.as_str(),
            stored.player.location.x,
            stored.player.location.y
        ),
        (TO, 120, 140)
    );
    let mut world = trial.world.lease().await;
    let online = &world.online[&trial.target.name];
    assert_eq!(
        (
            online.location.map.as_str(),
            online.location.x,
            online.location.y
        ),
        (TO, 120, 140)
    );
    assert_eq!(
        world.storage_revisions.get(&trial.target.name).copied(),
        Some(stored.revision)
    );
    let view = world.take_session_view(&trial.target.name).unwrap();
    assert_eq!(
        view.subscription
            .map(|subscription| subscription.map_id)
            .as_deref(),
        Some(TO)
    );
    assert!(
        world.key_holders.is_empty(),
        "the holds end with the command"
    );
    drop(world);
    assert!(matches!(
        target_messages.try_recv(),
        Ok(S2cMsg::ActionResult { ref ability, .. }) if ability == "task-recall/召回交互"
    ));
    assert!(matches!(
        target_messages.try_recv(),
        Ok(S2cMsg::EnterMap { ref map_id, x: 120, y: 140, .. }) if map_id == TO
    ));
    assert!(crate::session::outgoing::game_messages(&response).is_empty());
}

#[tokio::test]
async fn a_target_on_a_battle_map_stays_and_the_actor_is_told_why() {
    // Arrange: the target's map does not allow recalls (pk mode 2).
    let mut trial = trial(2).await;
    let target_revision = trial.world.lease().await.storage_revisions[&trial.target.name];
    let mut response = Out::new();

    // Act
    let result = recall(&mut trial, &mut response).await;

    // Assert
    result.unwrap();
    let texts: Vec<String> = crate::session::outgoing::game_messages(&response)
        .into_iter()
        .filter_map(|message| match message {
            S2cMsg::Chat { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["对方所在的地图不能召唤"]);
    let stored = crate::db::load_player_record(&trial.storage_url, "recall-b", &trial.target.name)
        .unwrap()
        .unwrap();
    assert_eq!(
        (stored.player.location.map.as_str(), stored.revision),
        (FROM, target_revision)
    );
    let world = trial.world.lease().await;
    assert_eq!(world.online[&trial.target.name].location.map, FROM);
    assert!(
        world.key_holders.is_empty(),
        "the hold on the target ends with the rejection"
    );
}
