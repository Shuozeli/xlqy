//! Client team variables reach a teammate through the world (stage 3a): the
//! actor's command checks the teammate where it stands and sets them once
//! the actor's change is committed; the teammate's owner is not asked.

use super::*;
use crate::task_ir::TaskRemoteClientTeamVariableIntent;
use crate::world::World;

const MAP: &str = "组队变量地图";

fn hero(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 30,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

/// The actor and a teammate, both online, the two members of one team.
async fn pair() -> (SharedWorld, PlayerState, PlayerState, String) {
    let world = crate::world::share(World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    ));
    let (actor, target) = (hero("组队甲"), hero("组队乙"));
    register_online_player(&world, "team-a", &actor)
        .await
        .unwrap();
    register_online_player(&world, "team-b", &target)
        .await
        .unwrap();
    let party_id = {
        let mut world = world.lease().await;
        world.parties.accept_invite(&actor.name, &target).unwrap();
        world
            .parties
            .find_by_member(&actor.name)
            .unwrap()
            .id
            .clone()
    };
    (world, actor, target, party_id)
}

fn intent(
    target: &PlayerState,
    party_id: &str,
    actor_map: &str,
) -> TaskRemoteClientTeamVariableIntent {
    TaskRemoteClientTeamVariableIntent {
        target_name: target.name.clone(),
        actor_map: actor_map.into(),
        party_id: party_id.into(),
        name: "组队变量".into(),
        value: 7,
    }
}

#[tokio::test]
async fn a_teammate_s_variable_is_set_once_the_actor_commits() {
    // Arrange
    let (world, actor, target, party_id) = pair().await;

    // Act
    let prepared = prepare_remote_client_team_variable_intents(
        &actor,
        &world,
        vec![intent(&target, &party_id, MAP)],
    )
    .await
    .unwrap();
    let (result, hold) = commit_remote_client_team_variable_proposals(
        &world, "team-a", &mut 0, &actor, false, "", prepared,
    )
    .await;
    drop(hold);

    // Assert
    result.unwrap();
    assert_eq!(
        world.lease().await.client_script_variables[&target.name].get("组队变量"),
        Some(&7)
    );
}

#[tokio::test]
async fn a_teammate_on_another_map_is_not_changed() {
    // Arrange
    let (world, actor, target, party_id) = pair().await;

    // Act
    let prepared = prepare_remote_client_team_variable_intents(
        &actor,
        &world,
        vec![intent(&target, &party_id, "别的地图")],
    )
    .await
    .unwrap();

    // Assert
    assert!(prepared.is_empty());
}

#[tokio::test]
async fn a_rejected_plan_leaves_the_teammate_unchanged() {
    // Arrange
    let (world, actor, target, party_id) = pair().await;
    let prepared = prepare_remote_client_team_variable_intents(
        &actor,
        &world,
        vec![intent(&target, &party_id, MAP)],
    )
    .await
    .unwrap();

    // Act: the actor's command failed before its commit.
    reject_remote_client_team_variable_proposals(prepared);

    // Assert
    assert_eq!(
        world.lease().await.client_script_variables[&target.name].get("组队变量"),
        None
    );
}
