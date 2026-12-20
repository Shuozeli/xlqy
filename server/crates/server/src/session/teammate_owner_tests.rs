//! A remote teammate mutation lands in the world (stage 3a): the actor's
//! command holds the teammate, plans the change on its world copy, writes
//! both rows together and sends the teammate's client its update; the
//! teammate's owner is not asked.

use xlqy3_shared::models::{PlayerState, S2cMsg};

use super::*;
use crate::task_ir::{TaskRemoteTeammateMutationIntent, TaskTeammateMutation};
use crate::world::World;

const MAP: &str = "队友修改地图";

fn hero(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        map: MAP.into(),
        level: 30,
        gold: 1_000,
        ..PlayerState::default()
    }
}

#[tokio::test]
async fn a_teammate_gets_gold_without_its_owner() {
    // Arrange: the actor and a teammate, stored, online and the two members
    // of one team; the world knows the teammate's row revision.
    let world = crate::world::share(World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    ));
    let storage_dir =
        std::env::temp_dir().join(format!("xlqy3-teammate-owner-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&storage_dir).unwrap();
    let storage_url = format!("sqlite://{}", storage_dir.join("save.sqlite3").display());
    crate::db::init_schema(&storage_url).unwrap();
    let (actor, teammate) = (hero("队长丙"), hero("队员丁"));
    crate::db::save_player(&storage_url, "mate-a", &actor).unwrap();
    crate::db::save_player(&storage_url, "mate-b", &teammate).unwrap();
    let revision_of = |account: &str, name: &str| {
        crate::db::load_player_record(&storage_url, account, name)
            .unwrap()
            .unwrap()
            .revision
    };
    let mut actor_revision = revision_of("mate-a", &actor.name);
    register_online_player(&world, "mate-a", &actor)
        .await
        .unwrap();
    register_online_player(&world, "mate-b", &teammate)
        .await
        .unwrap();
    let (party_id, mut lane) = {
        let mut world = world.lease().await;
        world
            .storage_revisions
            .insert(teammate.name.clone(), revision_of("mate-b", &teammate.name));
        world.parties.accept_invite(&actor.name, &teammate).unwrap();
        (
            crate::party::XlqyPartyExt::id_string(
                world
                    .parties
                    .find_by_member(&actor.name)
                    .unwrap(),
            ),
            world
                .mailboxes
                .messages
                .take_receiver(&teammate.name)
                .unwrap(),
        )
    };
    let intent = TaskRemoteTeammateMutationIntent {
        target_name: teammate.name.clone(),
        actor_map: MAP.into(),
        party_id,
        mutation: TaskTeammateMutation::GiveGold { value: 100 },
    };

    // Act
    let result = world_job::storage::acting_for(world_job::storage::new_holder(), async {
        let prepared = prepare_remote_teammate_mutation_intents(&actor, &world, vec![intent])
            .await
            .unwrap();
        assert_eq!(prepared.len(), 1);
        let (result, hold) = commit_remote_teammate_mutation_proposals(
            &world,
            "mate-a",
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

    // Assert: the row, the copy and the revision moved together; the
    // teammate's client gets the gold update.
    result.unwrap();
    let stored = crate::db::load_player_record(&storage_url, "mate-b", &teammate.name)
        .unwrap()
        .unwrap();
    assert_eq!(stored.player.gold, 1_100);
    let world = world.lease().await;
    assert_eq!(world.online[&teammate.name].gold, 1_100);
    assert_eq!(world.storage_revisions[&teammate.name], stored.revision);
    assert!(matches!(
        lane.try_recv(),
        Ok(S2cMsg::GoldUpdate { gold: 1_100, .. })
    ));
}

#[test]
fn a_teammate_task_step_reaches_its_client_table_and_ends_the_task() {
    // Arrange: 太公佑奖励.txt:54-57. The teammate has no open script, and its
    // client still holds the step before the last.
    const QUEST: &str = "青炔火玉";
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = crate::task_ir::TaskIrCatalogue::load(&data).unwrap();
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().task_objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load_with_ir(&data, &ir).unwrap();
    let (actor, mut teammate) = (hero("女侠"), hero("少侠"));
    crate::task_state::activate_from_source(&mut teammate, QUEST, QUEST, 2, false).unwrap();
    crate::task_state::set_source_var(&mut teammate, QUEST, 2).unwrap();
    for player in [&actor, &teammate] {
        world.online.insert(player.name.clone(), player.clone());
    }
    world.parties.accept_invite(&actor.name, &teammate).unwrap();
    let party_id = crate::party::XlqyPartyExt::id_string(
        world
            .parties
            .find_by_member(&actor.name)
            .unwrap(),
    );
    synchronize_source_client_variables(&mut world, &teammate);

    // Act
    let name = QUEST.to_string();
    let plan = plan_teammate_mutation_in(
        &world,
        &teammate,
        actor.name.clone(),
        MAP.into(),
        party_id,
        vec![
            TaskTeammateMutation::SetVariable {
                name: name.clone(),
                value: 3,
            },
            TaskTeammateMutation::SetLog { name, value: 3 },
        ],
    )
    .unwrap_or_else(|error| panic!("teammate plan refused: {error}"));
    apply_teammate_mutation_in(&mut world, plan, 1);

    // Assert
    assert_eq!(world.client_script_variables[&teammate.name][QUEST], 3);
    let stored = &world.online[&teammate.name];
    assert_eq!(crate::task_state::source_log(stored, QUEST), 3);
    assert_eq!(
        stored.task_state.records[QUEST].status,
        xlqy3_shared::models::TaskLifecycleStatus::Completed
    );
}
