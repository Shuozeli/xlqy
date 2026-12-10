use super::destination;
use crate::{
    assistant::*,
    skills::SkillCatalogue,
    world::{npc_view, SessionVisibility, World},
};
use rand::{rngs::mock::StepRng, Rng, SeedableRng};
use std::collections::HashMap;
use xlqy3_shared::models::{EntityState, NpcTemplate, PlayerState};

fn fixture(city: bool) -> (World, PlayerState) {
    let mut passability = crate::passability::PassabilityMap::new();
    if city {
        passability.insert_test_map_with_city(
            "测试",
            16,
            32,
            vec![0; 512],
            [[0, 0], [1024, 0], [1024, 1024], [0, 1024]],
        );
    } else {
        passability.insert_test_map("测试", 16, 32, vec![0; 512]);
    }
    let mut world = World::new(
        HashMap::new(),
        SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    let player = PlayerState {
        name: "测试者".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "测试".into(),
            x: 32,
            y: 16,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            speed: 5,
            ..Default::default()
        },
        actor: xlqy3_shared::models::ActorState {
            entity_state: EntityState::Stand,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut runtime = Runtime::default();
    runtime
        .start(
            1,
            0,
            Config {
                activities: vec![],
                attack_skills: vec![],
                support_skills: vec![],
            },
        )
        .unwrap();
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    (world, player)
}

fn corridor_fixture() -> (World, PlayerState, SessionVisibility) {
    let (mut world, mut player) = fixture(false);
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map("测试", 7, 1, vec![0; 7]);
    world.data_mut().passability = passability;
    world.data_mut().npc_templates.insert(
        "拦路怪".into(),
        NpcTemplate {
            name: "拦路怪".into(),
            source_class: 4,
            life_max: 100,
            ..Default::default()
        }
        .into(),
    );
    world.spawn_map("测试", &[("拦路怪".into(), 1, 224, 16)]);
    player.actor.entity_state = EntityState::Run;
    world
        .assistant_runtimes
        .get_mut(&player.name)
        .unwrap()
        .last_random_destination = (416, 16);
    let views = world.maps["测试"]
        .npcs
        .iter()
        .map(npc_view)
        .collect::<Vec<_>>();
    let visibility = SessionVisibility::new(
        &player.name,
        &player.location.map,
        player.location.x,
        player.location.y,
        &views,
    );
    (world, player, visibility)
}

fn corridor_roam_intent() -> Intent {
    Intent::NavigateToRoam {
        run_id: 1,
        revision: 1,
        navigation_id: 8,
        allow_auto_mount: true,
    }
}

#[test]
fn standing_city_sample_is_remembered_but_does_not_start_source_run() {
    // Arrange
    let (mut world, player) = fixture(true);
    let mut rng = StepRng::new(0, 0);
    // Act
    let result = destination(&player, &mut world, 1, 1, &mut rng);
    // Assert
    assert_eq!(result, Err("roam-destination-city"));
    assert_eq!(
        world.assistant_runtimes[&player.name].last_random_destination,
        (100, 100)
    );
}

#[test]
fn moving_reuses_random_point_not_target_pursuit_and_does_not_recheck_city() {
    for pose in [EntityState::Run, EntityState::MountedRun] {
        // Arrange
        let (mut world, mut player) = fixture(true);
        player.actor.entity_state = pose;
        let runtime = world.assistant_runtimes.get_mut(&player.name).unwrap();
        runtime.last_random_destination = (300, 400);
        runtime.target = Some(TargetLease {
            entity_id: "追逐对象".into(),
            activity: ActivityKind::Combat,
            acquired_at_ms: 0,
            last_observed_at_ms: 0,
        });
        runtime.pending_navigation_id = Some(37);
        let mut rng = rand::rngs::StdRng::seed_from_u64(5);
        let mut untouched = rng.clone();
        // Act
        let result = destination(&player, &mut world, 1, 1, &mut rng);
        // Assert
        assert_eq!(result, Ok((300, 400)));
        assert_eq!(rng.gen::<u64>(), untouched.gen::<u64>());
    }
}

#[test]
fn stand_after_a_dismount_attempt_selects_fresh_destination() {
    // Arrange
    let (mut world, player) = fixture(false);
    world
        .assistant_runtimes
        .get_mut(&player.name)
        .unwrap()
        .last_random_destination = (300, 400);
    let mut rng = StepRng::new(0, 0);
    // Act
    let result = destination(&player, &mut world, 1, 1, &mut rng);
    // Assert
    assert_eq!(result, Ok((100, 100)));
}

#[test]
fn stale_request_cannot_mutate_random_memory_or_draw_rng() {
    for (run, revision) in [(0, 1), (1, 0), (2, 1)] {
        // Arrange
        let (mut world, player) = fixture(false);
        let mut rng = rand::rngs::StdRng::seed_from_u64(5);
        let mut untouched = rng.clone();
        // Act
        let result = destination(&player, &mut world, run, revision, &mut rng);
        // Assert
        assert_eq!(result, Err("stale-assistant-roam"));
        assert_eq!(
            world.assistant_runtimes[&player.name].last_random_destination,
            (0, 0)
        );
        assert_eq!(rng.gen::<u64>(), untouched.gen::<u64>());
    }
}

#[test]
fn production_plan_uses_remembered_destination_and_real_pathfinder() {
    // Arrange
    let (mut world, mut player) = fixture(false);
    player.actor.entity_state = EntityState::Run;
    world
        .assistant_runtimes
        .get_mut(&player.name)
        .unwrap()
        .last_random_destination = (300, 400);
    let intent = Intent::NavigateToRoam {
        run_id: 1,
        revision: 1,
        navigation_id: 8,
        allow_auto_mount: true,
    };
    // Act
    let (execution, message) =
        plan_roam_navigation(&player, &mut world, &intent, 55, 1750).unwrap();
    // Assert
    assert_eq!(execution.fixed_destination, Some((288, 400)));
    assert_eq!(
        world.assistant_runtimes[&player.name].last_random_destination,
        (300, 400)
    );
    assert!(!execution.waypoints.is_empty());
    assert_eq!(
        (
            execution.run_id,
            execution.runtime_revision,
            execution.navigation_id
        ),
        (1, 1, 8)
    );
    let xlqy3_shared::models::S2cMsg::ActorMotionPlan { plan } = message else {
        panic!("motion plan")
    };
    assert_eq!(plan.movement_id, 55);
    assert_eq!(plan.server_started_at_ms, 1750);
    assert_eq!(plan.waypoints.len(), execution.waypoints.len());
    assert_eq!(
        plan.requested_destination.map(|point| (point.x, point.y)),
        Some((300, 400))
    );
    assert_eq!(
        plan.waypoints.last().map(|point| (point.x, point.y)),
        Some((288, 400))
    );
}

#[test]
fn visible_standing_npc_blocks_roam_path_at_the_previous_cell() {
    // Arrange
    let (mut world, player, visibility) = corridor_fixture();
    let occupancy = source_visible_npc_occupancy(&player, &world, &visibility);
    let intent = corridor_roam_intent();

    // Act
    let (route, _) =
        plan_roam_navigation_with_occupancy(&player, &mut world, &intent, 55, 1750, &occupancy)
            .unwrap();

    // Assert
    assert!(occupancy.contains_point(224, 16));
    assert_eq!(route.fixed_destination, Some((160, 16)));
    assert_eq!(route.waypoints.last(), Some(&(160, 16)));
}

#[test]
fn vacated_npc_cell_allows_roam_to_reach_its_remembered_destination() {
    // Arrange
    let (mut world, player, visibility) = corridor_fixture();
    world.maps.get_mut("测试").unwrap().npcs[0].state = EntityState::Run;
    let occupancy = source_visible_npc_occupancy(&player, &world, &visibility);
    let intent = corridor_roam_intent();

    // Act
    let (route, _) =
        plan_roam_navigation_with_occupancy(&player, &mut world, &intent, 55, 1750, &occupancy)
            .unwrap();

    // Assert
    assert!(!occupancy.contains_point(224, 16));
    assert_eq!(route.fixed_destination, Some((416, 16)));
    assert_eq!(route.waypoints.last(), Some(&(416, 16)));
}

#[test]
fn same_visible_npc_stand_to_run_vacates_roam_cell_without_moving_or_restarting() {
    // Arrange: the source DoStand marks the NPC's current cell; the first
    // RandomMove FindPath can only reach the cell before that standing actor.
    let (mut world, player, visibility) = corridor_fixture();
    let npc = &world.maps["测试"].npcs[0];
    let actor_id = npc.id.clone();
    let actor_position = (npc.x, npc.y);
    let run_id = world.assistant_runtimes[&player.name].run_id;
    let intent = corridor_roam_intent();
    let standing = source_visible_npc_occupancy(&player, &world, &visibility);
    let (blocked_route, blocked_message) =
        plan_roam_navigation_with_occupancy(&player, &mut world, &intent, 55, 1750, &standing)
            .unwrap();

    // Act: source DoRun clears SetObst(0) in the same cell after FindPath
    // succeeds. A fresh route attempt sees the same introduced actor and the
    // same Assistant run; only its pose/obstacle contribution has changed.
    world.maps.get_mut("测试").unwrap().npcs[0].state = EntityState::Run;
    let running = source_visible_npc_occupancy(&player, &world, &visibility);
    let (clear_route, clear_message) =
        plan_roam_navigation_with_occupancy(&player, &mut world, &intent, 56, 1790, &running)
            .unwrap();

    // Assert: the identity and coordinates did not change, but the original
    // source-obstacle cell is now traversable in the *same* Assistant run.
    let same_actor = &world.maps["测试"].npcs[0];
    assert_eq!(same_actor.id, actor_id);
    assert_eq!((same_actor.x, same_actor.y), actor_position);
    assert_eq!(same_actor.state, EntityState::Run);
    assert!(visibility.source_npc_visible(&player.location.map, &actor_id));
    assert!(standing.contains_point(actor_position.0, actor_position.1));
    assert!(!running.contains_point(actor_position.0, actor_position.1));
    assert_eq!(blocked_route.fixed_destination, Some((160, 16)));
    assert!(!blocked_route.waypoints.contains(&actor_position));
    assert_eq!(clear_route.fixed_destination, Some((416, 16)));
    assert!(clear_route.waypoints.contains(&actor_position));
    assert_eq!(blocked_route.run_id, run_id);
    assert_eq!(clear_route.run_id, run_id);
    assert_eq!(world.assistant_runtimes[&player.name].run_id, run_id);
    let xlqy3_shared::models::S2cMsg::ActorMotionPlan { plan: blocked_plan } = blocked_message
    else {
        panic!("first RandomMove motion plan")
    };
    let xlqy3_shared::models::S2cMsg::ActorMotionPlan { plan: clear_plan } = clear_message else {
        panic!("second RandomMove motion plan")
    };
    assert_eq!((blocked_plan.run_id, clear_plan.run_id), (run_id, run_id));
    assert_eq!((blocked_plan.movement_id, clear_plan.movement_id), (55, 56));
}

#[test]
fn mounted_roam_uses_mount_grid_not_the_occupied_on_foot_cell() {
    // Arrange
    let (mut world, mut player, visibility) = corridor_fixture();
    player.actor.entity_state = EntityState::MountedRun;
    player.mount_active = true;
    player.derived.mount_id = 1;
    player.inventory.equip[8] = Some(Default::default());
    let occupancy = source_visible_npc_occupancy(&player, &world, &visibility);
    let intent = corridor_roam_intent();

    // Act
    let (route, _) =
        plan_roam_navigation_with_occupancy(&player, &mut world, &intent, 55, 1750, &occupancy)
            .unwrap();

    // Assert
    assert!(player.is_mounted());
    assert!(occupancy.contains_point(224, 16));
    assert_eq!(route.fixed_destination, Some((416, 16)));
    assert_eq!(route.waypoints.last(), Some(&(416, 16)));
}

#[test]
fn new_visible_obstacle_on_roam_waypoint_stops_source_run() {
    // Arrange: the NPC begins running and only stands on the next waypoint
    // after the player has already traversed the first two cells.
    let (mut world, mut player, visibility) = corridor_fixture();
    world.maps.get_mut("测试").unwrap().npcs[0].state = EntityState::Run;
    let occupancy = source_visible_npc_occupancy(&player, &world, &visibility);
    let intent = corridor_roam_intent();
    let (mut route, _) =
        plan_roam_navigation_with_occupancy(&player, &mut world, &intent, 55, 1750, &occupancy)
            .unwrap();
    (player.location.x, player.location.y) = (160, 16);
    route.waypoint_index = 2;
    world.maps.get_mut("测试").unwrap().npcs[0].state = EntityState::Stand;

    // Act
    let outcome = advance_navigation_visible(&mut route, &mut player, &world, &visibility, 1790);

    // Assert
    assert_eq!(outcome, NavigationAdvance::Blocked);
    assert_eq!((player.location.x, player.location.y), (160, 16));
}

#[test]
fn hidden_chase_target_while_running_emits_a_fresh_roam_navigation_id() {
    // Arrange: the NPC still exists for OnRun's current path, but this
    // connection's next Assistant observation no longer includes it.
    let (mut world, mut player, _) = corridor_fixture();
    player.motion.move_running = true;
    let target_id = world.maps["测试"].npcs[0].id.clone();
    let runtime = world.assistant_runtimes.get_mut(&player.name).unwrap();
    runtime.target = Some(TargetLease {
        entity_id: target_id.clone(),
        activity: ActivityKind::Combat,
        acquired_at_ms: 0,
        last_observed_at_ms: 0,
    });
    runtime.pending_navigation_id = Some(7);
    runtime.phase = Phase::Pursuing;
    let hidden = SessionVisibility::new(
        &player.name,
        &player.location.map,
        player.location.x,
        player.location.y,
        &[],
    );
    let observation = observe_world_visible(&player, &world, &hidden);
    let chase = Intent::NavigateToEntity {
        run_id: 1,
        revision: 1,
        navigation_id: 7,
        activity: ActivityKind::Combat,
        target_entity_id: target_id.clone(),
        desired_range_x: 0,
        desired_range_y: 0,
        desired_distance: None,
    };
    let (route, _) = plan_navigation(&player, &world, &chase, 55, 0).unwrap();
    world
        .assistant_navigations
        .insert(player.name.clone(), route);

    // Act
    let intents = world
        .assistant_runtimes
        .get_mut(&player.name)
        .unwrap()
        .tick(
            1_000,
            &observation.player,
            &observation.targets,
            &observation.skills,
        );

    // Assert
    assert!(observation.targets.is_empty());
    assert!(world.maps["测试"].find_npc(&target_id).is_some());
    assert_eq!(world.assistant_navigations[&player.name].navigation_id, 7);
    let [Intent::NavigateToRoam { navigation_id, .. }] = intents.as_slice() else {
        panic!("expected a fresh roam intent, got {intents:?}");
    };
    assert_ne!(*navigation_id, 7);
    assert_eq!(
        world.assistant_runtimes[&player.name].pending_navigation_id,
        Some(*navigation_id)
    );
}

#[test]
fn stop_restart_and_config_edit_preserve_random_destination() {
    // Arrange
    let (mut world, _) = fixture(false);
    let runtime = world.assistant_runtimes.get_mut("测试者").unwrap();
    runtime.last_random_destination = (300, 400);
    let config = runtime.config.clone().unwrap();
    // Act
    runtime.stop(StopReason::UserRequested);
    runtime.start(2, runtime.revision, config.clone()).unwrap();
    runtime.update_config(config).unwrap();
    // Assert
    assert_eq!(runtime.last_random_destination, (300, 400));
}

#[test]
fn real_roam_navigation_arrives_at_grid_endpoint_without_false_blocked_result() {
    // Arrange: raw random pixel is not the grid centre the pathfinder returns.
    let (mut world, mut player) = fixture(false);
    player.actor.entity_state = EntityState::Run;
    world
        .assistant_runtimes
        .get_mut(&player.name)
        .unwrap()
        .last_random_destination = (300, 405);
    let intent = Intent::NavigateToRoam {
        run_id: 1,
        revision: 1,
        navigation_id: 8,
        allow_auto_mount: true,
    };
    let (mut execution, _) = plan_roam_navigation(&player, &mut world, &intent, 55, 1750).unwrap();
    let endpoint = execution.fixed_destination.unwrap();
    // Act: normal movement engine, no direct position mutation or target teleport.
    let mut result = NavigationAdvance::Progress;
    for callback in 1..=200 {
        result = advance_navigation(&mut execution, &mut player, &world, 1750 + callback * 100);
        if result != NavigationAdvance::Progress {
            break;
        }
    }
    // Assert
    assert_eq!(result, NavigationAdvance::Reached);
    assert_eq!((player.location.x, player.location.y), endpoint);
    assert_eq!(endpoint, (288, 400));
    assert_eq!(
        world.assistant_runtimes[&player.name].last_random_destination,
        (300, 405)
    );
}
