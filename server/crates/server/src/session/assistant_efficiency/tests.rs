use super::*;
use crate::{assistant, skills::SkillCatalogue, world::World};
use std::collections::HashMap;
use xlqy3_shared::models::*;

#[tokio::test]
async fn active_efficiency_charm_uses_ordinary_authority_and_enters_source_wait() {
    // Arrange
    let mut player = PlayerState {
        name: "效率保护测试".into(),
        map: "测试地图".into(),
        ..Default::default()
    };
    player.inventory.bag[2] = Some(ItemSlot {
        name: "随机传送符".into(),
        quantity: 1,
        source_instance_id: 21,
        ..Default::default()
    });
    player.inventory.normalize_source_item_order();
    player.effects.item_use_cooldown = 1;
    let mut runtime = assistant::Runtime::default();
    runtime
        .start_at(
            8,
            0,
            assistant::Config {
                activities: Vec::new(),
                attack_skills: Vec::new(),
                support_skills: Vec::new(),
            },
            0,
        )
        .unwrap();
    let run_id = runtime.run_id;
    let runtime_revision = runtime.revision;
    let mut world = World::new(
        HashMap::new(),
        SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    let world = crate::world::share(world);
    let selection = assistant::item_use::select_exact(&player.inventory, "随机传送符").unwrap();
    let mut revision = 0;
    let mut bytes = crate::session::Out::new();
    let mut visibility = SessionVisibility::new(&player.name, &player.map, 0, 0, &[]);

    // Act
    execute(
        "efficiency-test",
        &mut revision,
        &mut player,
        &world,
        "invalid://native-world-without-storage",
        &mut bytes,
        &mut None,
        &mut visibility,
        1_000,
        run_id,
        runtime_revision,
        selection,
    )
    .await
    .unwrap();

    // Assert: the ordinary cooldown rejection remains authoritative, while
    // source AutoUseItem has already entered its six-callback wait and counted
    // the attempted random charm use.
    assert_eq!(player.inventory.bag[2].as_ref().unwrap().quantity, 1);
    assert!(matches!(
        crate::session::outgoing::game_messages(&bytes).remove(0),
        S2cMsg::ActionResult {
            kind: ActionKind::ItemUse,
            result: ActionResultKind::Rejected,
            reason,
            ..
        } if reason == "item-cooldown"
    ));
    let world = world.lease().await;
    let runtime = &world.assistant_runtimes[&player.name];
    assert_eq!(runtime.charm_wait_for_test(), (6, true));
    assert_eq!(runtime.item_use_attempts.get("随机传送符"), Some(&1));
}

#[tokio::test]
async fn the_scroll_gets_the_same_way_without_the_wait_of_a_charm() {
    // Arrange
    let mut player = PlayerState {
        name: "效率保护卷轴".into(),
        map: "测试地图".into(),
        ..Default::default()
    };
    player.inventory.bag[2] = Some(ItemSlot {
        name: "随机传送卷轴".into(),
        quantity: 1,
        source_instance_id: 21,
        ..Default::default()
    });
    player.inventory.normalize_source_item_order();
    player.effects.item_use_cooldown = 1;
    let config = assistant::Config {
        activities: Vec::new(),
        attack_skills: Vec::new(),
        support_skills: Vec::new(),
    };
    let mut runtime = assistant::Runtime::default();
    runtime.start_at(8, 0, config, 0).unwrap();
    let (run_id, runtime_revision) = (runtime.run_id, runtime.revision);
    let mut world = World::new(
        HashMap::new(),
        SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    let name = player.name.clone();
    world.assistant_runtimes.insert(name.clone(), runtime);
    let selection = crate::travel_scrolls::for_the_assistant(&player, &world).unwrap();
    let world = crate::world::share(world);
    let mut out = crate::session::Out::new();
    let mut visibility = SessionVisibility::new(&name, &player.map, 0, 0, &[]);

    // Act
    execute(
        "efficiency-test",
        &mut 0,
        &mut player,
        &world,
        "invalid://native-world-without-storage",
        &mut out,
        &mut None,
        &mut visibility,
        1_000,
        run_id,
        runtime_revision,
        selection,
    )
    .await
    .unwrap();

    // Assert
    let world = world.lease().await;
    let runtime = &world.assistant_runtimes[&name];
    assert_eq!(runtime.charm_wait_for_test(), (0, false));
    assert_eq!(runtime.item_use_attempts.get("随机传送卷轴"), Some(&1));
}

#[tokio::test]
async fn charm_route_stop_keeps_last_accepted_pos_for_the_next_run() {
    // Arrange: a charm interrupts an Assistant route between two Pos packets.
    let mut player = PlayerState {
        name: "符停止路线".into(),
        map: "符测试地图".into(),
        x: 110,
        y: 105,
        speed: 5,
        life: 100,
        life_max: 100,
        entity_state: EntityState::Run,
        move_running: true,
        move_run_start_x: 100,
        move_run_start_y: 100,
        ..Default::default()
    };
    player.inventory.bag[2] = Some(ItemSlot {
        name: "随机传送符".into(),
        quantity: 1,
        source_instance_id: 21,
        ..Default::default()
    });
    player.inventory.normalize_source_item_order();
    player.effects.item_use_cooldown = 1;
    let mut runtime = assistant::Runtime::default();
    runtime
        .start_at(
            8,
            0,
            assistant::Config {
                activities: vec![],
                attack_skills: vec![],
                support_skills: vec![],
            },
            0,
        )
        .unwrap();
    runtime.phase = assistant::Phase::Pursuing;
    runtime.pending_navigation_id = Some(42);
    let (run_id, runtime_revision) = (runtime.run_id, runtime.revision);
    let mut world = World::new(
        HashMap::new(),
        SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.maps.insert(
        player.map.clone(),
        crate::world::MapInstance::new(player.map.clone()),
    );
    world.online.insert(player.name.clone(), player.clone());
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    world.assistant_navigations.insert(
        player.name.clone(),
        assistant::NavigationExecution {
            movement_id: 55,
            reaffirm_seq: 0,
            navigation_id: 42,
            run_id,
            runtime_revision,
            map_id: player.map.clone(),
            target_entity_id: String::new(),
            route_destination: (224, 112),
            pending_destination: None,
            fixed_destination: Some((224, 112)),
            desired_range_x: 0,
            desired_range_y: 0,
            desired_distance: None,
            waypoints: vec![(160, 112), (224, 112)],
            waypoint_index: 0,
            last_accepted_checkpoint: (100, 100),
            last_advanced_at_ms: 1_000,
            speed: 5,
            presentation_replan: None,
            next_route: None,
        },
    );
    let mut peer = world.maps[&player.map].observe();
    let world = crate::world::share(world);
    let selection = assistant::item_use::select_exact(&player.inventory, "随机传送符").unwrap();
    let mut revision = 0;
    let mut bytes = crate::session::Out::new();
    let mut visibility = SessionVisibility::new(&player.name, &player.map, player.x, player.y, &[]);

    // Act: the real charm adapter retires the route before ordinary item use.
    execute(
        "efficiency-test",
        &mut revision,
        &mut player,
        &world,
        "invalid://native-world-without-storage",
        &mut bytes,
        &mut None,
        &mut visibility,
        1_000,
        run_id,
        runtime_revision,
        selection,
    )
    .await
    .unwrap();

    // Assert: owner and peers stop the typed plan, and the next Run uses the
    // source server's accepted Pos rather than the rendered partial frame.
    assert_eq!(crate::movement::source_server_position(&player), (100, 100));
    assert!(
        std::iter::from_fn(|| peer.try_recv().ok()).any(|message| matches!(
            message,
            S2cMsg::ActorMotionStopped {
                movement_id: 55,
                ..
            }
        ))
    );
    assert_eq!(
        crate::movement::begin_run(&mut player, 5),
        crate::movement::RunStart::Started
    );
    assert_eq!(
        (player.move_run_start_x, player.move_run_start_y),
        (100, 100)
    );
}
