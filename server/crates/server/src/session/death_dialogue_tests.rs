use super::*;
use std::path::Path;
use xlqy3_shared::models::{DialogueNodeKind, Gender};

fn dialogue_response() -> C2sMsg {
    C2sMsg::DialogueResponse {
        interaction_id: "death-interaction".into(),
        node_id: "death-node".into(),
        kind: xlqy3_shared::models::DialogueResponseKind::Choose,
        choice_id: "return-city".into(),
        input_value: String::new(),
    }
}

#[test]
fn only_dead_detached_dialogue_response_preserves_running_assistant() {
    // Arrange
    let message = dialogue_response();

    // Act / Assert
    assert!(preserves_assistant_for_dead_detached_dialogue(
        true,
        Some(false),
        &message,
    ));
    assert!(!preserves_assistant_for_dead_detached_dialogue(
        false,
        Some(false),
        &message,
    ));
    assert!(!preserves_assistant_for_dead_detached_dialogue(
        true,
        Some(true),
        &message,
    ));
    assert!(!preserves_assistant_for_dead_detached_dialogue(
        true, None, &message
    ));
    assert!(!preserves_assistant_for_dead_detached_dialogue(
        true,
        Some(false),
        &C2sMsg::Move {
            dest_x: 1,
            dest_y: 2,
        },
    ));
}

fn death_dialogue_world(player: &PlayerState) -> SharedWorld {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut world = crate::world::World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().task_ir =
        Some(crate::task_ir::TaskIrCatalogue::load(&data).expect("selected task IR"));
    world.data_mut().source_portals =
        crate::teleport::SourcePortalCatalogue::load(&data).expect("selected source maps");
    world.maps.insert(
        player.map.clone(),
        crate::world::MapInstance::new(player.map.clone()),
    );
    world.maps.insert(
        "杭州城".into(),
        crate::world::MapInstance::new("杭州城".into()),
    );
    world.online.insert(player.name.clone(), player.clone());
    crate::world::share(world)
}

#[tokio::test]
async fn lethal_player_hit_starts_the_exact_source_revive_menu() {
    // Arrange
    let mut player = PlayerState {
        name: "复活链测试者".into(),
        map: "试炼幻境".into(),
        gender: Gender::Male,
        life: 0,
        life_max: 1_000,
        dead: true,
        ..PlayerState::default()
    };
    let world = death_dialogue_world(&player);

    // Act
    let (mut publication, advance) = begin_source_player_death_dialogue(&mut player, &world)
        .await
        .expect("source death dialogue");
    publication.synchronize_durable_variables(&player);
    publication.publish(&world).await;

    // Assert
    let Some(S2cMsg::DialogueNode {
        kind,
        choices,
        requires_response,
        allow_cancel,
        ..
    }) = advance.message
    else {
        panic!("death script did not yield a dialogue node");
    };
    assert_eq!(kind, DialogueNodeKind::Choice);
    assert_eq!(
        choices
            .iter()
            .map(|choice| (choice.source_ordinal, choice.label.as_str()))
            .collect::<Vec<_>>(),
        [
            (1, "1.回城复活"),
            (2, "2.还魂丹原地复活"),
            (3, "3.花费仙币原地复活"),
        ]
    );
    assert!(requires_response);
    assert!(!allow_cancel);
    assert!(player.dead);
    assert_eq!(player.life, 0);
    assert!(world
        .lease()
        .await
        .task_dialogues
        .contains_key(&player.name));
}

#[tokio::test]
async fn an_instance_that_revives_its_dead_player_closes_the_revive_menu() {
    // Arrange: dead on a floor, with the menu open
    let mut player = PlayerState {
        name: "复活链测试者".into(),
        map: "天乾@beast_valley:2".into(),
        life: 0,
        life_max: 1_000,
        dead: true,
        ..PlayerState::default()
    };
    let world = death_dialogue_world(&player);
    let (publication, _) = begin_source_player_death_dialogue(&mut player, &world)
        .await
        .unwrap();
    publication.publish(&world).await;
    let transfer = crate::dungeon::exit_transfer(&*world.lease().await, true, "");
    let mut writer = Out::new();
    let mut visibility = SessionVisibility::new(&player.name, &player.map, 0, 0, &[]);

    // Act
    instance::deliver_dungeon_event(
        "account",
        &mut 1,
        &mut player,
        &world,
        &mut writer,
        &mut None,
        &mut visibility,
        crate::dungeon::DungeonSessionEvent::Transfer(transfer),
    )
    .await
    .unwrap();

    // Assert
    assert!(!player.dead);
    assert!(!world.lease().await.task_dialogues.contains_key(&player.name));
    assert!(outgoing::game_messages(&writer).iter().any(|message| matches!(
        message,
        S2cMsg::DialogueNode { kind: DialogueNodeKind::End, .. }
    )));
}

#[test]
fn dead_players_may_only_answer_detached_source_dialogues() {
    // Arrange
    let cases = [
        ((true, false), Some(true)),
        ((true, true), Some(false)),
        ((false, false), Some(true)),
        ((false, true), None),
    ];

    // Act / Assert
    for ((dead, requires_entity), expected) in cases {
        assert_eq!(
            prevalidate_dialogue_response_target(dead, requires_entity),
            expected
        );
    }
}

#[tokio::test]
async fn return_to_city_choice_revives_and_relocates_the_dead_player() {
    // Arrange
    let mut player = PlayerState {
        name: "回城复活测试者".into(),
        map: "试炼幻境".into(),
        gender: Gender::Female,
        life: 0,
        life_max: 1_000,
        dead: true,
        ..PlayerState::default()
    };
    let world = death_dialogue_world(&player);
    let (mut publication, advance) = begin_source_player_death_dialogue(&mut player, &world)
        .await
        .expect("source death dialogue");
    publication.synchronize_durable_variables(&player);
    publication.publish(&world).await;
    let S2cMsg::DialogueNode {
        interaction_id,
        node_id,
        choices,
        ..
    } = advance.message.expect("revive menu")
    else {
        panic!("death script did not yield a dialogue node");
    };
    let choice_id = choices[0].id.clone();
    let mut dialogue = world
        .lease()
        .await
        .task_dialogues
        .remove(&player.name)
        .expect("published death dialogue");

    // Act
    let suspended = {
        let mut world = world.lease().await;
        let online_players = world.source_connection_snapshot();
        let crate::world::World {
            data: game_data,
            maps,
            source_drops,
            source_death_scripts,
            ..
        } = &mut *world;
        let crate::world::GameData {
            task_ir,
            task_objectives,
            items,
            crafting,
            skills,
            source_portals,
            passability,
            source_flowers,
            ..
        } = &**game_data;
        dialogue
            .respond_with_authoritative_world_runtime_input(
                &interaction_id,
                &node_id,
                xlqy3_shared::models::DialogueResponseKind::Choose,
                &choice_id,
                "",
                &mut player,
                task_objectives,
                items,
                crafting,
                skills,
                task_ir.as_ref().expect("task IR"),
                &online_players,
                maps,
                source_portals,
                passability,
                source_drops,
                source_flowers,
                source_death_scripts,
            )
            .expect("return-to-city response")
    };
    let sleep_deadline = dialogue
        .source_sleep_deadline()
        .expect("source revive effect delay");
    tokio::time::sleep(sleep_deadline.saturating_duration_since(Instant::now())).await;
    let response = {
        let mut world = world.lease().await;
        let online_players = world.source_connection_snapshot();
        let crate::world::World {
            data: game_data,
            maps,
            source_drops,
            source_death_scripts,
            ..
        } = &mut *world;
        let crate::world::GameData {
            task_ir,
            task_objectives,
            items,
            crafting,
            skills,
            source_portals,
            passability,
            source_flowers,
            ..
        } = &**game_data;
        dialogue
            .resume_source_sleep_with_authoritative_world_runtime(
                &mut player,
                task_objectives,
                items,
                crafting,
                skills,
                task_ir.as_ref().expect("task IR"),
                &online_players,
                maps,
                source_portals,
                passability,
                source_drops,
                source_flowers,
                source_death_scripts,
            )
            .expect("elapsed return-to-city response")
    };

    // Assert
    assert!(!suspended.complete);
    assert!(!suspended.mutated);
    assert!(response.complete);
    assert!(response.mutated);
    assert!(response.effects.travel_changed);
    assert!(!player.dead);
    assert_eq!(
        player.entity_state,
        xlqy3_shared::models::EntityState::Stand
    );
    // The selected `SpcRelive(..., 0)` does not call AddSpcLife and left a
    // 0-life character that could not attack. User decision 2026-11-23:
    // return-to-city revival restores a tenth of maximum life.
    assert_eq!(player.life, 100);
    assert_eq!(player.map, "杭州城");
    assert!(player.return_x > 0 && player.return_y > 0);
}

fn respond_in_world(
    world: &mut crate::world::World,
    dialogue: &mut crate::task_ir::TaskDialogueSession,
    player: &mut PlayerState,
    message: &S2cMsg,
    ordinal: usize,
) -> crate::task_ir::DialogueAdvance {
    let S2cMsg::DialogueNode {
        interaction_id,
        node_id,
        choices,
        ..
    } = message
    else {
        panic!("expected a dialogue node");
    };
    let choice_id = choices[ordinal].id.clone();
    let online_players = world.source_connection_snapshot();
    let crate::world::World {
        data: game_data,
        maps,
        source_drops,
        source_death_scripts,
        ..
    } = world;
    let crate::world::GameData {
        task_ir,
        task_objectives,
        items,
        crafting,
        skills,
        source_portals,
        passability,
        source_flowers,
        ..
    } = &**game_data;
    dialogue
        .respond_with_authoritative_world_runtime_input(
            interaction_id,
            node_id,
            xlqy3_shared::models::DialogueResponseKind::Choose,
            &choice_id,
            "",
            player,
            task_objectives,
            items,
            crafting,
            skills,
            task_ir.as_ref().expect("task IR"),
            &online_players,
            maps,
            source_portals,
            passability,
            source_drops,
            source_flowers,
            source_death_scripts,
        )
        .expect("dialogue response")
}

fn resume_in_world(
    world: &mut crate::world::World,
    dialogue: &mut crate::task_ir::TaskDialogueSession,
    player: &mut PlayerState,
) -> crate::task_ir::DialogueAdvance {
    let online_players = world.source_connection_snapshot();
    let crate::world::World {
        data: game_data,
        maps,
        source_drops,
        source_death_scripts,
        ..
    } = world;
    let crate::world::GameData {
        task_ir,
        task_objectives,
        items,
        crafting,
        skills,
        source_portals,
        passability,
        source_flowers,
        ..
    } = &**game_data;
    dialogue
        .resume_source_sleep_with_authoritative_world_runtime(
            player,
            task_objectives,
            items,
            crafting,
            skills,
            task_ir.as_ref().expect("task IR"),
            &online_players,
            maps,
            source_portals,
            passability,
            source_drops,
            source_flowers,
            source_death_scripts,
        )
        .expect("elapsed sleep")
}

#[tokio::test]
async fn failed_paid_revive_reopens_the_source_revive_menu() {
    // Arrange
    let mut player = PlayerState {
        name: "复活缺钱测试者".into(),
        map: "试炼幻境".into(),
        gender: Gender::Male,
        level: 30,
        life: 0,
        life_max: 1_000,
        dead: true,
        gold: 0,
        ..PlayerState::default()
    };
    let world = death_dialogue_world(&player);
    let (mut publication, advance) = begin_source_player_death_dialogue(&mut player, &world)
        .await
        .expect("source death dialogue");
    publication.synchronize_durable_variables(&player);
    publication.publish(&world).await;
    let mut dialogue = world
        .lease()
        .await
        .task_dialogues
        .remove(&player.name)
        .expect("published death dialogue");
    let paid_menu = {
        let mut world = world.lease().await;
        respond_in_world(
            &mut world,
            &mut dialogue,
            &mut player,
            advance.message.as_ref().expect("revive menu"),
            2,
        )
    };
    let weak = {
        let mut world = world.lease().await;
        respond_in_world(
            &mut world,
            &mut dialogue,
            &mut player,
            paid_menu.message.as_ref().expect("paid revive menu"),
            0,
        )
    };
    assert!(!weak.complete);
    let sleep_deadline = dialogue
        .source_sleep_deadline()
        .expect("source revive effect delay");
    tokio::time::sleep(sleep_deadline.saturating_duration_since(Instant::now())).await;

    // Act
    let resumed = {
        let mut world = world.lease().await;
        resume_in_world(&mut world, &mut dialogue, &mut player)
    };

    // Assert
    assert!(player.dead);
    assert!(resumed
        .effects
        .system_messages
        .iter()
        .any(|text| text == "金钱不足"));
    let Some(S2cMsg::DialogueNode { kind, choices, .. }) = resumed.message else {
        panic!("a failed paid revive must re-send the revive menu");
    };
    assert_eq!(kind, DialogueNodeKind::Choice);
    assert_eq!(
        choices
            .iter()
            .map(|choice| choice.label.as_str())
            .collect::<Vec<_>>(),
        ["1.回城复活", "2.还魂丹原地复活", "3.花费仙币原地复活"]
    );
    assert!(!resumed.complete);
}

#[tokio::test]
async fn a_scroll_journey_ends_the_open_dialogue_before_the_new_map() {
    // Arrange: a living player with a dialogue still open on the server
    let mut player = PlayerState {
        name: "卷轴旅人".into(),
        map: "试炼幻境".into(),
        life: 0,
        life_max: 1_000,
        dead: true,
        ..PlayerState::default()
    };
    let world = death_dialogue_world(&player);
    let (publication, _) = begin_source_player_death_dialogue(&mut player, &world)
        .await
        .unwrap();
    publication.publish(&world).await;
    (player.dead, player.life) = (false, 1_000);
    world
        .lease()
        .await
        .online
        .insert(player.name.clone(), player.clone());
    let mut writer = Out::new();

    // Act
    v3::handle_v3_action(
        &mut player,
        &world,
        &mut writer,
        &mut Vec::new(),
        &mut Vec::new(),
        xlqy3_shared::v3::codec::V3ActionKind::LandScrollTravel,
        "杭州城".into(),
        0,
        0,
        0,
        0,
        Default::default(),
    )
    .await
    .unwrap();

    // Assert
    let messages = outgoing::game_messages(&writer);
    let ended = messages.iter().position(|message| {
        matches!(
            message,
            S2cMsg::DialogueNode {
                kind: DialogueNodeKind::End,
                ..
            }
        )
    });
    let entered = messages
        .iter()
        .position(|message| matches!(message, S2cMsg::EnterMap { .. }));
    assert_eq!(player.map, "杭州城");
    assert!(!world
        .lease()
        .await
        .task_dialogues
        .contains_key(&player.name));
    assert!(ended.is_some() && ended < entered, "{ended:?} {entered:?}");
}
