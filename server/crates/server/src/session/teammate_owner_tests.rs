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
    world.save_to(&storage_url);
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
                world.parties.find_by_member(&actor.name).unwrap(),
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
    let result = world_job::turn::in_one_go("the change", async {
        let prepared = prepare_remote_teammate_mutation_intents(&actor, &world, vec![intent])
            .await
            .unwrap();
        assert_eq!(prepared.len(), 1);
        commit_remote_teammate_mutation_proposals(
            &world,
            "mate-a",
            &mut actor_revision,
            &actor,
            false,
            prepared,
        )
        .await;
        Ok::<_, anyhow::Error>(())
    })
    .await;

    // Assert: the row, the copy and the revision moved together; the
    // teammate's client gets the gold update.
    result.unwrap();
    world.saves_written().await.unwrap();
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
        world.parties.find_by_member(&actor.name).unwrap(),
    );
    synchronize_source_client_variables(&mut world, &teammate);

    // Act
    let name = QUEST.to_string();
    let plan = plan_teammate_mutation_in(
        &world,
        &teammate,
        &actor,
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
    apply_teammate_mutation_in(&mut world, plan);

    // Assert
    assert_eq!(world.client_script_variables[&teammate.name][QUEST], 3);
    let stored = &world.online[&teammate.name];
    assert_eq!(crate::task_state::source_log(stored, QUEST), 3);
    assert_eq!(
        stored.task_state.records[QUEST].status,
        xlqy3_shared::models::TaskLifecycleStatus::Completed
    );
}

/// Both had finished a task of a couple before; `mutations` come to the
/// teammate, who has it as finished without a step.
fn after_a_finished_task(task: &str, mutations: Vec<TaskTeammateMutation>) -> PlayerState {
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
    let (mut actor, mut teammate) = (hero("女侠"), hero("少侠"));
    actor.gender = xlqy3_shared::models::Gender::Female;
    teammate.gender = xlqy3_shared::models::Gender::Male;
    crate::task_state::activate_from_source(&mut teammate, task, task, 1, false).unwrap();
    crate::task_state::complete(&mut teammate, task).unwrap();
    crate::task_state::delete_source_log(&mut teammate, task).unwrap();
    for player in [&actor, &teammate] {
        world.online.insert(player.name.clone(), player.clone());
    }
    world.parties.accept_invite(&actor.name, &teammate).unwrap();
    let party = world.parties.find_by_member(&actor.name).unwrap();
    let party_id = crate::party::XlqyPartyExt::id_string(party);

    let plan =
        plan_teammate_mutation_in(&world, &teammate, &actor, MAP.into(), party_id, mutations)
            .unwrap_or_else(|error| panic!("teammate plan refused: {error}"));
    apply_teammate_mutation_in(&mut world, plan);
    world.online[&teammate.name].clone()
}

/// Refused, it would end the connection of whoever takes the task.
#[test]
fn a_finished_task_is_no_obstacle_for_the_actor() {
    const TASK: &str = "风花雪月";
    let name = TASK.to_string();

    // Act
    let teammate = after_a_finished_task(TASK, vec![TaskTeammateMutation::AddLog { name }]);

    // Assert
    assert!(crate::task_state::is_completed(&teammate, TASK));
}

#[test]
fn a_new_couple_has_the_finished_tasks_open_again() {
    const TASK: &str = "感受平淡";
    let name = TASK.to_string();
    let started = TaskTeammateMutation::SetLog {
        name: name.clone(),
        value: 1,
    };

    // Act
    let teammate = after_a_finished_task(
        TASK,
        vec![
            TaskTeammateMutation::MakePartner,
            TaskTeammateMutation::DeleteLog { name: name.clone() },
            TaskTeammateMutation::AddLog { name },
            started,
        ],
    );

    // Assert
    let record = &teammate.task_state.records[TASK];
    let active = xlqy3_shared::models::TaskLifecycleStatus::Active;
    assert_eq!((record.status, record.step), (active, 1));
}

/// The actor's own half is in the world when the other half is planned. Asked
/// about the actor as it is then, every pair looks like one already.
#[test]
fn the_other_half_of_a_pair_follows_an_actor_who_has_changed_already() {
    use xlqy3_shared::models::Gender;

    let single = |name: &str| hero(name);
    let of = |name: &str, partner: &str, married: bool| PlayerState {
        partner: partner.into(),
        married,
        ..hero(name)
    };
    let pupil = |name: &str, level: u8, master: &str| PlayerState {
        level,
        master: master.into(),
        ..hero(name)
    };
    let master = |name: &str, prentice: &str| PlayerState {
        prentice: prentice.into(),
        ..hero(name)
    };
    const HE: &str = "少侠";
    const SHE: &str = "女侠";
    for (step, before, after, other, wanted) in [
        (
            TaskTeammateMutation::MakePartner,
            single(HE),
            of(HE, SHE, false),
            single(SHE),
            (HE, false, ""),
        ),
        (
            TaskTeammateMutation::MakeMarry,
            of(HE, SHE, false),
            of(HE, SHE, true),
            of(SHE, HE, false),
            (HE, true, ""),
        ),
        (
            TaskTeammateMutation::FreePartner,
            of(HE, SHE, false),
            single(HE),
            of(SHE, HE, false),
            ("", false, ""),
        ),
        (
            TaskTeammateMutation::FreeMarry,
            of(HE, SHE, true),
            single(HE),
            of(SHE, HE, true),
            ("", false, ""),
        ),
        (
            TaskTeammateMutation::BecomeMaster,
            single(HE),
            master(HE, SHE),
            pupil(SHE, 20, ""),
            ("", false, HE),
        ),
        (
            TaskTeammateMutation::ReleaseMaster,
            master(HE, SHE),
            single(HE),
            pupil(SHE, 30, HE),
            ("", false, ""),
        ),
    ] {
        // Arrange
        let mut world = World::new(
            HashMap::new(),
            crate::skills::SkillCatalogue::default(),
            crate::passability::PassabilityMap::new(),
            crate::mounts::MountCatalogue::default(),
        );
        let other = PlayerState {
            gender: Gender::Female,
            ..other
        };
        for player in [&after, &other] {
            world.online.insert(player.name.clone(), player.clone());
        }
        world.parties.create(&after);
        world.parties.accept_invite(HE, &other).unwrap();
        let party = world.parties.find_by_member(HE).unwrap();
        let party_id = crate::party::XlqyPartyExt::id_string(party);
        let name = format!("{step:?}");

        // Act
        let plan =
            plan_teammate_mutation_in(&world, &other, &before, MAP.into(), party_id, vec![step]);

        // Assert
        let plan = plan.unwrap_or_else(|error| panic!("{name} left her out: {error}"));
        let her = &plan.target;
        assert_eq!(
            (her.partner.as_str(), her.married, her.master.as_str()),
            wanted,
            "{name}"
        );
    }
}
