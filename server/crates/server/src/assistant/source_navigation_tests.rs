use crate::{assistant::*, movement, passability::PassabilityMap, world::World};
use engine_clock::controlled_clock_at;
use std::{collections::HashMap, path::Path, time::Duration};
use xlqy3_shared::models::{EntityState, PlayerState};

fn world(passability: PassabilityMap) -> World {
    World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    )
}

fn execution(player: &PlayerState, world: &World, destination: (u16, u16)) -> NavigationExecution {
    let path = world
        .data
        .passability
        .find_source_path(
            &player.location.map,
            player.location.x,
            player.location.y,
            destination.0,
            destination.1,
            player.is_mounted(),
        )
        .expect("source route");
    NavigationExecution {
        movement_id: 1,
        reaffirm_seq: 0,
        navigation_id: 1,
        run_id: 1,
        runtime_revision: 1,
        map_id: player.location.map.clone(),
        target_entity_id: String::new(),
        route_destination: destination,
        pending_destination: None,
        fixed_destination: Some(path.effective_end),
        desired_range_x: 0,
        desired_range_y: 0,
        desired_distance: None,
        waypoints: path.waypoints,
        waypoint_index: 0,
        last_accepted_checkpoint: (player.location.x, player.location.y),
        last_advanced_at_ms: 0,
        speed: u16::from(player.derived.speed),
        presentation_replan: None,
    }
}

#[test]
fn fresh_assistant_route_keeps_the_last_server_checkpoint_after_a_partial_frame_stop() {
    // Arrange: DoStand removed the old route after a rendered frame, but no
    // NM_SPC_POS accepted that frame as the source server's m_X/Y.
    let mut passability = PassabilityMap::new();
    passability.insert_test_map("test", 16, 16, vec![0; 256]);
    let mut world = world(passability);
    world.data_mut().npc_templates.insert(
        "enemy".into(),
        xlqy3_shared::models::NpcTemplate {
            name: "enemy".into(),
            source_class: 4,
            life_max: 100,
            ..Default::default()
        }
        .into(),
    );
    world.spawn_map("test", &[("enemy".into(), 1, 416, 112)]);
    let target_entity_id = world.maps["test"].npcs[0].id.clone();
    let mut player = PlayerState {
        location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 110, y: 105, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 5, ..Default::default() },
        ..Default::default()
    };
    movement::retain_stopped_route_checkpoint(&mut player, "test", (100, 100));
    let intent = Intent::NavigateToEntity {
        run_id: 2,
        revision: 2,
        navigation_id: 2,
        activity: ActivityKind::Combat,
        target_entity_id,
        desired_range_x: 0,
        desired_range_y: 0,
        desired_distance: None,
    };

    // Act: the client still finds a path from its local rendered coordinate.
    let (route, plan) = plan_navigation(&player, &world, &intent, 2, 1_000).unwrap();

    // Assert: the server's checkpoint origin is separate from presentation.
    assert_eq!(route.last_accepted_checkpoint, (100, 100));
    assert!(
        matches!(plan, xlqy3_shared::models::S2cMsg::ActorMotionPlan { plan }
        if (plan.from.x, plan.from.y) == (110, 105))
    );
}

fn waypoint_boundary_fixture(
    waypoints: &[(u16, u16)],
) -> (World, PlayerState, NavigationExecution) {
    let mut map = PassabilityMap::new();
    map.insert_test_map("test", 8, 8, vec![0; 64]);
    let world = world(map);
    let player = PlayerState {
        location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 160, y: 80, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 8, ..Default::default() },
        actor: xlqy3_shared::models::ActorState { entity_state: EntityState::Run, ..Default::default() },
        motion: xlqy3_shared::models::MotionRuntime { move_running: true, ..Default::default() },
        ..Default::default()
    };
    let mut route = execution(&player, &world, *waypoints.last().unwrap());
    route.waypoints = waypoints.to_vec();
    (world, player, route)
}

#[test]
fn nonterminal_waypoint_continues_moving_in_the_same_source_frame() {
    // Arrange: OnRun begins this callback exactly at a nonterminal node.
    let mut map = PassabilityMap::new();
    map.insert_test_map("test", 8, 8, vec![0; 64]);
    let world = world(map);
    let mut player = PlayerState {
        location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 160, y: 80, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 8, ..Default::default() },
        actor: xlqy3_shared::models::ActorState { entity_state: EntityState::Run, ..Default::default() },
        motion: xlqy3_shared::models::MotionRuntime { move_running: true, ..Default::default() },
        ..Default::default()
    };
    let mut route = execution(&player, &world, (288, 144));
    route.waypoints = vec![(160, 80), (224, 112), (288, 144)];
    let original_waypoints = route.waypoints.clone();

    // Act: source OnRun increments the cursor and then moves in this frame.
    let result = advance_navigation(&mut route, &mut player, &world, 40);

    // Assert: consuming the node must not add an idle 40 ms source frame.
    assert_eq!(result, NavigationAdvance::Progress);
    assert_eq!((player.location.x, player.location.y), (176, 88));
    assert_eq!(route.waypoint_index, 1);
    assert_eq!(route.last_advanced_at_ms, 40);
    assert_eq!(route.waypoints, original_waypoints);
    assert_eq!(route.movement_id, 1);
}

#[test]
fn newly_selected_nonterminal_occupancy_does_not_cancel_this_source_frame() {
    // Arrange: the old node is clear, but the next nonterminal node is occupied.
    let (world, mut player, mut route) =
        waypoint_boundary_fixture(&[(160, 80), (224, 80), (288, 80)]);
    let mut occupancy = crate::passability::SourceNpcOccupancy::default();
    occupancy.mark(224, 80);

    // Act: OnRun only checks the old node before consuming it in this frame.
    let result = advance_navigation_with_occupancy(&mut route, &mut player, &world, 40, &occupancy);

    // Assert: the new nonterminal node is checked on the next frame instead.
    assert_eq!(result, NavigationAdvance::Progress);
    assert_eq!((player.location.x, player.location.y), (176, 80));
    assert_eq!(route.waypoint_index, 1);
}

#[test]
fn consumed_node_still_rejects_a_malformed_nonadjacent_waypoint() {
    // Arrange: unlike a source FindPath route, this internal cursor skips a cell.
    let (world, mut player, mut route) =
        waypoint_boundary_fixture(&[(160, 80), (352, 80), (416, 80)]);

    // Act
    let result = advance_navigation(&mut route, &mut player, &world, 40);

    // Assert: the one-frame source exception cannot legalize a malformed jump.
    assert_eq!(result, NavigationAdvance::Blocked);
    assert_eq!((player.location.x, player.location.y), (160, 80));
}

#[test]
fn unmounted_low_obstacle_at_new_nonterminal_node_waits_until_the_next_frame() {
    // Arrange: the mounted FindPath is retained after arriving at its first
    // clear node. Unmounting makes the following nonterminal LOW_OBST blocked.
    let mut map = PassabilityMap::new();
    let mut cells = vec![0; 64];
    cells[2 * 8 + 3] = crate::passability::LOW_OBST;
    map.insert_test_map("test", 8, 8, cells);
    let world = world(map);
    let mut player = PlayerState {
        mount_active: true,
        location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 96, y: 80, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 8, mount_id: 1, ..Default::default() },
        actor: xlqy3_shared::models::ActorState { entity_state: EntityState::MountedRun, ..Default::default() },
        motion: xlqy3_shared::models::MotionRuntime { move_running: true, ..Default::default() },
        ..Default::default()
    };
    player.inventory.equip[8] = Some(Default::default());
    assert!(player.is_mounted());
    let mut route = execution(&player, &world, (288, 80));
    assert_eq!(route.waypoints, vec![(160, 80), (224, 80), (288, 80)]);
    player.location.x = 160;
    player.mount_active = false;
    player.actor.entity_state = EntityState::Run;

    // Act: OnRun checks the clear old node and takes one partial step.
    let result = advance_navigation(&mut route, &mut player, &world, 40);

    // Assert: LOW_OBST at the new nonterminal node is checked next frame.
    assert_eq!(result, NavigationAdvance::Progress);
    assert_eq!((player.location.x, player.location.y), (176, 80));
    assert_eq!(route.waypoint_index, 1);
    assert!(!world.data.passability.is_passable("test", 224, 80, false));
}

#[test]
fn newly_selected_terminal_occupancy_stops_before_deferred_repath_even_mounted() {
    for mounted in [false, true] {
        // Arrange: a different deferred destination cannot bypass the old
        // route's terminal check, and source OnRun has no mount exemption here.
        let (world, mut player, mut route) = waypoint_boundary_fixture(&[(160, 80), (224, 80)]);
        player.mount_active = mounted;
        player.derived.mount_id = 1;
        player.inventory.equip[8] = Some(Default::default());
        assert_eq!(player.is_mounted(), mounted);
        route.pending_destination = Some((160, 176));
        let mut occupancy = crate::passability::SourceNpcOccupancy::default();
        occupancy.mark(224, 80);

        // Act
        let result =
            advance_navigation_with_occupancy(&mut route, &mut player, &world, 40, &occupancy);

        // Assert
        assert_eq!(result, NavigationAdvance::Blocked, "mounted={mounted}");
        assert_eq!((player.location.x, player.location.y), (160, 80));
        assert_eq!(route.pending_destination, Some((160, 176)));
        assert_eq!(route.waypoints, vec![(160, 80), (224, 80)]);
        assert!(route.presentation_replan.is_none());
    }
}

#[test]
fn deferred_repath_from_an_offcenter_origin_takes_a_source_step() {
    // Arrange: a source FindPath can begin at a partially advanced position;
    // its returned waypoints are centred, but its origin need not be.
    let mut map = PassabilityMap::new();
    map.insert_test_map("test", 8, 8, vec![0; 64]);
    let world = world(map);
    let mut player = PlayerState {
        location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 120, y: 100, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 5, ..Default::default() },
        actor: xlqy3_shared::models::ActorState { entity_state: EntityState::Run, ..Default::default() },
        motion: xlqy3_shared::models::MotionRuntime { move_running: true, ..Default::default() },
        ..Default::default()
    };
    let mut route = execution(&player, &world, (288, 112));
    route.waypoints = vec![(120, 100), (288, 112)];
    route.pending_destination = Some((120, 200));

    // Act
    let result = advance_navigation(&mut route, &mut player, &world, 40);

    // Assert: no fabricated Blocked stop after a successful fresh FindPath.
    assert_eq!(result, NavigationAdvance::Progress);
    assert_eq!((player.location.x, player.location.y), (110, 105));
    assert_eq!(route.waypoints.first(), Some(&(96, 144)));
    assert_eq!(route.presentation_replan.as_ref().unwrap().from, (120, 100));
}

#[test]
fn deferred_repath_keeps_the_boundary_origin_and_moves_in_the_same_frame() {
    // Arrange: a retained Run has a new raw destination at its old first node.
    let (world, mut player, mut route) =
        waypoint_boundary_fixture(&[(160, 80), (224, 80), (288, 80)]);
    route.last_accepted_checkpoint = (96, 80);
    route.pending_destination = Some((160, 176));

    // Act
    let result = advance_navigation(&mut route, &mut player, &world, 40);

    // Assert: FindPath originates at the node, but does not consume this frame.
    assert_eq!(result, NavigationAdvance::Progress);
    assert_eq!((player.location.x, player.location.y), (160, 88));
    assert_eq!(route.route_destination, (160, 176));
    assert_eq!(route.pending_destination, None);
    assert_eq!(route.waypoint_index, 0);
    assert_eq!(route.last_accepted_checkpoint, (160, 80));
    let replan = route.presentation_replan.as_ref().unwrap();
    assert_eq!(replan.from, (160, 80));
    assert_eq!(replan.server_started_at_ms, 0);
    assert_eq!(replan.waypoints.last(), Some(&(160, 176)));
}

#[test]
fn retained_run_uses_current_speed_on_the_next_source_frame() {
    // Arrange: source OnRun has already begun a path at speed 2.
    let mut map = PassabilityMap::new();
    map.insert_test_map("test", 8, 8, vec![0; 64]);
    let world = world(map);
    let mut player = PlayerState {
        location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 96, y: 16, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 2, ..Default::default() },
        actor: xlqy3_shared::models::ActorState { entity_state: EntityState::Run, ..Default::default() },
        motion: xlqy3_shared::models::MotionRuntime { move_running: true, ..Default::default() },
        ..Default::default()
    };
    let mut route = execution(&player, &world, (224, 16));
    let movement_id = route.movement_id;
    let waypoints = route.waypoints.clone();
    let first = advance_navigation(&mut route, &mut player, &world, 40);
    assert_eq!(first, NavigationAdvance::Progress);
    assert_eq!((player.location.x, player.location.y), (100, 16));
    player.derived.speed = 4;

    // Act
    let second = advance_navigation(&mut route, &mut player, &world, 80);

    // Assert: OnRun reads the live speed without FindPath, a new movement ID,
    // or a backwards jump to the beginning of an immutable render plan.
    assert_eq!(second, NavigationAdvance::Progress);
    assert_eq!((player.location.x, player.location.y), (108, 16));
    assert_eq!(route.movement_id, movement_id);
    assert_eq!(route.waypoints, waypoints);
    assert_eq!(route.speed, 4);
}

#[test]
fn assistant_waypoint_spends_the_shared_run_budget_once_before_an_extra_checkpoint() {
    // Arrange: one accepted position packet preceded this Assistant DoRun in
    // the same source second. The route's first waypoint is reached on frame
    // 16 and OnRun sends its position packet at the start of frame 17.
    let clock = controlled_clock_at(1_000_000);
    clock.pause().unwrap();
    let mut map = PassabilityMap::new();
    map.insert_test_map("test", 8, 8, vec![0; 64]);
    let mut world = world(map);
    world.set_simulation_clock(clock.clone());
    let mut player = PlayerState {
        location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 96, y: 80, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 2, ..Default::default() },
        actor: xlqy3_shared::models::ActorState { entity_state: EntityState::Run, ..Default::default() },
        ..Default::default()
    };
    movement::reset_runtime(&mut player, world.movement_timer_epoch, clock.now());
    assert_eq!(movement::begin_run(&mut player, 2), crate::movement::RunStart::Started);
    player.motion.move_checkpoints = 1;
    let mut route = execution(&player, &world, (288, 80));
    assert_eq!(route.last_accepted_checkpoint, (96, 80));
    route.last_advanced_at_ms = clock.unix_time_ms();
    clock.advance(Duration::from_millis(680)).unwrap();

    // Act: one Assistant-owned waypoint packet consumes the last allowance.
    let first = advance_navigation(&mut route, &mut player, &world, clock.unix_time_ms());
    let duplicate_tick = advance_navigation(&mut route, &mut player, &world, clock.unix_time_ms());

    // Assert: a subsequent nearby C2s Move in this second must use the same
    // budget and roll back to the latest accepted Run origin.
    assert_eq!(first, NavigationAdvance::Progress);
    assert_eq!(duplicate_tick, NavigationAdvance::Progress);
    assert_eq!(route.waypoint_index, 1);
    assert_eq!(route.last_accepted_checkpoint, (160, 80));
    assert_eq!((player.location.x, player.location.y), (164, 80));
    assert_eq!(player.motion.move_checkpoints, 2);
    assert_eq!(
        movement::source_checkpoint_decision(&player, 168, 80),
        movement::SourceCheckpointDecision::RollbackTooFast
    );
    assert_eq!(movement::rollback_to_run_start(&mut player), (96, 80));
    assert_eq!(player.motion.move_checkpoints, 2);
}

#[test]
fn assistant_waypoints_in_a_caught_up_batch_obey_the_global_second_boundary() {
    // Arrange: catch up 25 source frames spanning the server's shared 1 s
    // timer. At speed 5, OnRun reports waypoints in frames 8, 15, and 22;
    // only the last checkpoint belongs to the new global second.
    let clock = controlled_clock_at(1_000_000);
    clock.pause().unwrap();
    let mut map = PassabilityMap::new();
    map.insert_test_map("test", 16, 8, vec![0; 128]);
    let mut world = world(map);
    world.set_simulation_clock(clock.clone());
    clock.advance(Duration::from_millis(200)).unwrap();
    let mut player = PlayerState {
        location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 96, y: 80, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 5, ..Default::default() },
        actor: xlqy3_shared::models::ActorState { entity_state: EntityState::Run, ..Default::default() },
        ..Default::default()
    };
    movement::reset_runtime(&mut player, world.movement_timer_epoch, clock.now());
    assert_eq!(movement::begin_run(&mut player, 5), crate::movement::RunStart::Started);
    let mut route = execution(&player, &world, (416, 80));
    route.last_advanced_at_ms = clock.unix_time_ms();
    clock.advance(Duration::from_secs(1)).unwrap();

    // Act
    let result = advance_navigation(&mut route, &mut player, &world, clock.unix_time_ms());

    // Assert: two packets before the boundary, one after it. A second call
    // at the same timestamp cannot recount any waypoint.
    assert_eq!(result, NavigationAdvance::Progress);
    assert_eq!(route.waypoint_index, 3);
    assert_eq!(player.motion.move_checkpoints, 1);
    assert_eq!(
        player.motion.move_window_started,
        Some(world.movement_timer_epoch + Duration::from_secs(1))
    );
    let _ = advance_navigation(&mut route, &mut player, &world, clock.unix_time_ms());
    assert_eq!(player.motion.move_checkpoints, 1);
    assert_eq!(route.last_accepted_checkpoint, (288, 80));
}

#[test]
fn assistant_waypoint_distance_uses_the_last_accepted_server_position() {
    // Arrange: a mixed client checkpoint has left the source server farther
    // from the next locally rendered waypoint than RecvSpcPos permits.
    let clock = controlled_clock_at(1_000_000);
    clock.pause().unwrap();
    let mut map = PassabilityMap::new();
    map.insert_test_map("test", 8, 8, vec![0; 64]);
    let mut world = world(map);
    world.set_simulation_clock(clock.clone());
    let mut player = PlayerState {
        location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 96, y: 80, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 8, ..Default::default() },
        actor: xlqy3_shared::models::ActorState { entity_state: EntityState::Run, ..Default::default() },
        ..Default::default()
    };
    movement::reset_runtime(&mut player, world.movement_timer_epoch, clock.now());
    assert_eq!(movement::begin_run(&mut player, 8), crate::movement::RunStart::Started);
    let mut route = execution(&player, &world, (288, 80));
    route.last_accepted_checkpoint = (16, 80);
    player.location.x = 160;
    route.last_advanced_at_ms = clock.unix_time_ms();
    clock.advance(Duration::from_millis(40)).unwrap();

    // Act
    let result = advance_navigation(&mut route, &mut player, &world, clock.unix_time_ms());

    // Assert: actor presentation is at the waypoint, but authority is 144 px
    // behind it, so the packet rolls back without spending a speed credit.
    assert_eq!(result, NavigationAdvance::CheckpointRejected);
    assert_eq!((player.location.x, player.location.y), (96, 80));
    assert_eq!(player.motion.move_checkpoints, 0);
    assert_eq!(route.last_accepted_checkpoint, (16, 80));
}

#[test]
fn assistant_terminal_waypoint_is_counted_on_the_next_source_frame() {
    // Arrange: OnRun moves onto the final point in frame 8, then reports that
    // point and enters Stand in frame 9.
    let clock = controlled_clock_at(1_000_000);
    clock.pause().unwrap();
    let mut map = PassabilityMap::new();
    map.insert_test_map("test", 8, 8, vec![0; 64]);
    let mut world = world(map);
    world.set_simulation_clock(clock.clone());
    let mut player = PlayerState {
        location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 96, y: 80, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 4, ..Default::default() },
        actor: xlqy3_shared::models::ActorState { entity_state: EntityState::Run, ..Default::default() },
        ..Default::default()
    };
    movement::reset_runtime(&mut player, world.movement_timer_epoch, clock.now());
    assert_eq!(movement::begin_run(&mut player, 4), crate::movement::RunStart::Started);
    let mut route = execution(&player, &world, (160, 80));
    route.last_advanced_at_ms = clock.unix_time_ms();

    // Act / Assert: entering the waypoint is not yet a source position packet.
    clock.advance(Duration::from_millis(320)).unwrap();
    assert_eq!(
        advance_navigation(&mut route, &mut player, &world, clock.unix_time_ms()),
        NavigationAdvance::Progress
    );
    assert_eq!((player.location.x, player.location.y, player.motion.move_checkpoints), (160, 80, 0));

    clock.advance(Duration::from_millis(40)).unwrap();
    assert_eq!(
        advance_navigation(&mut route, &mut player, &world, clock.unix_time_ms()),
        NavigationAdvance::Reached
    );
    assert_eq!(player.motion.move_checkpoints, 1);
    assert_eq!(route.last_accepted_checkpoint, (160, 80));
}

#[test]
fn assistant_over_budget_waypoint_rolls_back_without_spending_another_credit() {
    // Arrange: an earlier Run consumed both speed-2 credits in this shared
    // second. DoRun changes the rollback origin but does not reset m_Check[7].
    let clock = controlled_clock_at(1_000_000);
    clock.pause().unwrap();
    let mut map = PassabilityMap::new();
    map.insert_test_map("test", 8, 8, vec![0; 64]);
    let mut world = world(map);
    world.set_simulation_clock(clock.clone());
    let mut player = PlayerState {
        location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 96, y: 80, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 2, ..Default::default() },
        actor: xlqy3_shared::models::ActorState { entity_state: EntityState::Run, ..Default::default() },
        ..Default::default()
    };
    movement::reset_runtime(&mut player, world.movement_timer_epoch, clock.now());
    player.motion.move_checkpoints = 2;
    assert_eq!(movement::begin_run(&mut player, 2), crate::movement::RunStart::Started);
    let mut route = execution(&player, &world, (288, 80));
    route.last_advanced_at_ms = clock.unix_time_ms();
    clock.advance(Duration::from_millis(680)).unwrap();

    // Act
    let result = advance_navigation(&mut route, &mut player, &world, clock.unix_time_ms());

    // Assert: the original server returns its latest Run start, and the
    // original client stops this route when that correction arrives.
    assert_eq!(result, NavigationAdvance::CheckpointRejected);
    assert_eq!((player.location.x, player.location.y), (96, 80));
    assert_eq!(player.motion.move_checkpoints, 2);
}

#[test]
fn finished_route_is_not_the_same_as_reaching_the_live_destination() {
    // Arrange: source-adjusted route end differs from a subsequently moved goal.
    let mut map = PassabilityMap::new();
    map.insert_test_map("test", 8, 8, vec![0; 64]);
    let world = world(map);
    let mut player = PlayerState {
        location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 100, y: 100, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 2, ..Default::default() },
        ..Default::default()
    };
    let mut route = execution(&player, &world, (224, 112));
    let endpoint = route.fixed_destination.unwrap();
    route.fixed_destination = Some((400, 112));
    route.waypoint_index = route.waypoints.len() - 1;
    (player.location.x, player.location.y) = endpoint;
    // Act: the original OnRun callback at the last node ends this route.
    let result = advance_navigation(&mut route, &mut player, &world, 40);
    // Assert: no movement or action-range claim, no fabricated collision.
    assert_eq!(result, NavigationAdvance::RouteFinished);
    assert_eq!((player.location.x, player.location.y), endpoint);
}

#[test]
fn deferred_dorun_destination_repaths_only_after_a_nonterminal_waypoint() {
    // Arrange: the enemy changes direction while the retained source path is
    // already running east. DoRun only writes m_Dest at this point.
    let mut passability = PassabilityMap::new();
    passability.insert_test_map("test", 16, 16, vec![0; 256]);
    let mut world = world(passability);
    world.data_mut().npc_templates.insert(
        "enemy".into(),
        xlqy3_shared::models::NpcTemplate {
            name: "enemy".into(),
            source_class: 4,
            life_max: 100,
            ..Default::default()
        }
        .into(),
    );
    world.spawn_map("test", &[("enemy".into(), 1, 416, 80)]);
    let target_id = world.maps["test"].npcs[0].id.clone();
    let mut player = PlayerState {
        location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 160, y: 80, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 2, ..Default::default() },
        actor: xlqy3_shared::models::ActorState { entity_state: EntityState::Run, ..Default::default() },
        ..Default::default()
    };
    let intent = Intent::NavigateToEntity {
        run_id: 1,
        revision: 1,
        navigation_id: 1,
        activity: ActivityKind::Combat,
        target_entity_id: target_id,
        desired_range_x: 0,
        desired_range_y: 0,
        desired_distance: None,
    };
    let (mut route, _) = plan_navigation(&player, &world, &intent, 1, 0).unwrap();
    let old_first_waypoint = route.waypoints[0];
    world.maps.get_mut("test").unwrap().npcs[0].x = 224;
    world.maps.get_mut("test").unwrap().npcs[0].y = 176;
    route.pending_destination = Some((224, 176));

    // Act: source frames may keep following the old path until OnRun consumes
    // its first waypoint; only that boundary is allowed to call FindPath.
    let mut changed_at = None;
    for frame in 1..=100 {
        let _ = advance_navigation(&mut route, &mut player, &world, frame * 40);
        if route.route_destination == (224, 176) {
            changed_at = Some((player.location.x, player.location.y));
            break;
        }
        assert_eq!(route.pending_destination, Some((224, 176)));
    }

    // Assert: the replan origin stays at the old waypoint, but source OnRun
    // immediately takes its first live-speed step toward the new destination.
    assert_eq!(changed_at, Some((224, 82)));
    assert_eq!(
        route.presentation_replan.as_ref().unwrap().from,
        old_first_waypoint
    );
    assert_eq!(route.pending_destination, None);
    assert_eq!(route.waypoints.last(), Some(&(224, 176)));
    let messages = motion_replanned(&mut route, &player, 2).expect("browser replan");
    assert!(matches!(
        &messages[0],
        xlqy3_shared::models::S2cMsg::ActorMotionStopped {
            movement_id: 1,
            position,
            reason: xlqy3_shared::models::MotionStopReason::Replanned,
            ..
        } if (position.x, position.y) == old_first_waypoint
    ));
    assert!(matches!(
        &messages[1],
        xlqy3_shared::models::S2cMsg::ActorMotionPlan { plan }
            if plan.movement_id == 2
                && (plan.from.x, plan.from.y) == old_first_waypoint
                && plan.waypoints.last().is_some_and(|point| (point.x, point.y) == (224, 176))
    ));
    assert_eq!(route.movement_id, 2);
    assert!(route.presentation_replan.is_none());
}

#[test]
fn invalid_exhausted_cursor_away_from_route_end_still_fails_closed() {
    // Arrange: a malformed route cursor did not actually reach its final node.
    let mut map = PassabilityMap::new();
    map.insert_test_map("test", 8, 8, vec![0; 64]);
    let world = world(map);
    let mut player = PlayerState {
        location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 100, y: 100, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 2, ..Default::default() },
        ..Default::default()
    };
    let mut route = execution(&player, &world, (224, 112));
    route.waypoint_index = route.waypoints.len();
    // Act
    let result = advance_navigation(&mut route, &mut player, &world, 40);
    // Assert
    assert_eq!(result, NavigationAdvance::Blocked);
    assert_eq!((player.location.x, player.location.y), (100, 100));
}

#[test]
fn trial_recovery_position_can_follow_source_routes_without_false_blocking() {
    // Arrange: recorded real E2E stop, using the source trial obstacle file.
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let world = world(PassabilityMap::load(&data));
    for origin in [(6600, 6396), (5480, 7100)] {
        for (speed, mounted) in (1..=10).flat_map(|speed| [(speed, false), (speed, true)]) {
            for destination in [(6560, 6730), (6090, 7145), (3000, 4000), (8000, 3000)] {
                let mut player = PlayerState {
                    mount_active: mounted,
                    location: xlqy3_shared::models::PlayerLocation { map: "试炼幻境".into(), x: origin.0, y: origin.1, ..Default::default() },
                    derived: xlqy3_shared::models::DerivedStats { speed: speed, mount_id: 1, ..Default::default() },
                    actor: xlqy3_shared::models::ActorState { entity_state: EntityState::Run, ..Default::default() },
                    ..Default::default()
                };
                player.inventory.equip[8] = Some(Default::default());
                assert_eq!(player.is_mounted(), mounted);
                let mut route = execution(&player, &world, destination);
                let endpoint = route.fixed_destination.unwrap();
                // Act: actual 40 ms frames through the complete source route.
                let mut result = NavigationAdvance::Progress;
                for frame in 1..=50_000 {
                    result = advance_navigation(&mut route, &mut player, &world, frame * 40);
                    if result != NavigationAdvance::Progress {
                        break;
                    }
                }
                // Assert
                assert_eq!(result, NavigationAdvance::Reached, "speed={speed}, mounted={mounted}, destination={destination:?}, waypoint={:?}, position=({}, {})", route.waypoints.get(route.waypoint_index), player.location.x, player.location.y);
                assert_eq!((player.location.x, player.location.y), endpoint);
            }
        }
    }
}

#[test]
fn source_diagonal_corner_contact_can_continue_on_the_next_frame() {
    // Arrange: the exact vertex belongs to the blocked orthogonal cell.
    let mut map = PassabilityMap::new();
    let mut cells = vec![0; 64];
    cells[2 * 8 + 3] = crate::passability::MAP_OBST;
    map.insert_test_map("test", 8, 8, cells);
    let world = world(map);
    let mut player = PlayerState {
        location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 188, y: 66, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 2, ..Default::default() },
        ..Default::default()
    };
    let mut route = execution(&player, &world, (224, 48));
    assert_eq!(route.waypoints[0], (224, 48));
    // Act
    let first = advance_navigation(&mut route, &mut player, &world, 40);
    let corner = (player.location.x, player.location.y);
    let second = advance_navigation(&mut route, &mut player, &world, 80);
    // Assert
    assert_eq!(first, NavigationAdvance::Progress);
    assert_eq!(corner, (192, 64));
    assert_eq!(second, NavigationAdvance::Progress);
    assert_eq!((player.location.x, player.location.y), (196, 62));
    assert!(
        !world
            .data
            .passability
            .is_segment_passable("test", 188, 66, 192, 64, false),
        "untrusted player checkpoint remains strict"
    );
}

#[test]
fn trial_off_center_escape_position_can_resume_toward_the_living_enemy() {
    // Arrange: second real browser stop after the exact-vertex correction.
    // KmNpc::OnRun checks the passable source waypoint before taking this step.
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let world = world(PassabilityMap::load(&data));
    let mut player = PlayerState {
        location: xlqy3_shared::models::PlayerLocation { map: "试炼幻境".into(), x: 5480, y: 7100, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 4, ..Default::default() },
        ..Default::default()
    };
    let mut route = execution(&player, &world, (6112, 7184));
    let waypoint = route.waypoints[0];
    assert!(world
        .data
        .passability
        .is_passable(&player.location.map, waypoint.0, waypoint.1, false));
    // Act: the real source-rate movement frame, not a teleport to the node.
    let result = advance_navigation(&mut route, &mut player, &world, 40);
    // Assert
    assert_ne!(
        result,
        NavigationAdvance::Blocked,
        "source waypoint={waypoint:?}, actual=({}, {})",
        player.location.x,
        player.location.y
    );
    assert_ne!((player.location.x, player.location.y), (5480, 7100));
}

#[test]
fn assistant_can_leave_a_blocked_source_origin_without_changing_the_obstacle() {
    for (dc, dr) in [
        (-1_i16, -1_i16),
        (0, -1),
        (1, -1),
        (-1, 0),
        (1, 0),
        (-1, 1),
        (0, 1),
        (1, 1),
    ] {
        // Arrange: original FindPath permits an occupied/blocked starting cell.
        let mut map = PassabilityMap::new();
        let mut cells = vec![0; 64];
        cells[2 * 8 + 2] = crate::passability::MAP_OBST;
        map.insert_test_map("test", 8, 8, cells);
        let world = world(map);
        let mut player = PlayerState {
            location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 160, y: 80, ..Default::default() },
            derived: xlqy3_shared::models::DerivedStats { speed: 2, ..Default::default() },
            ..Default::default()
        };
        let destination = ((160 + dc * 64) as u16, (80 + dr * 32) as u16);
        let mut route = execution(&player, &world, destination);
        // Act
        let mut result = NavigationAdvance::Progress;
        for frame in 1..=40 {
            result = advance_navigation(&mut route, &mut player, &world, frame * 40);
            if result != NavigationAdvance::Progress {
                break;
            }
        }
        // Assert
        assert_eq!(result, NavigationAdvance::Reached, "{dc},{dr}");
        assert_eq!((player.location.x, player.location.y), destination);
        assert!(!world.data.passability.is_passable("test", 160, 80, false));
        let raw_move = crate::passability::validate_move(
            &world.data.passability,
            "test",
            160,
            80,
            destination.0,
            destination.1,
            128,
            64,
            false,
        );
        assert_eq!(raw_move, (160, 80, false));
    }
}

#[test]
fn next_waypoint_collision_uses_current_mount_state_and_never_opens_hard_walls() {
    use crate::passability::{LOW_OBST, MAP_OBST};
    for (obstacle, mounted, expected) in [
        (LOW_OBST, false, NavigationAdvance::Blocked),
        (LOW_OBST, true, NavigationAdvance::Progress),
        (MAP_OBST, false, NavigationAdvance::Blocked),
        (MAP_OBST, true, NavigationAdvance::Blocked),
    ] {
        // Arrange: the retained path was generated before the collision changed.
        let mut map = PassabilityMap::new();
        map.insert_test_map("test", 8, 8, vec![0; 64]);
        let mut world = world(map);
        let mut player = PlayerState {
            mount_active: mounted,
            location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 160, y: 80, ..Default::default() },
            derived: xlqy3_shared::models::DerivedStats { speed: 2, mount_id: 1, ..Default::default() },
            ..Default::default()
        };
        player.inventory.equip[8] = Some(Default::default());
        assert_eq!(player.is_mounted(), mounted);
        let mut route = execution(&player, &world, (224, 80));
        let mut cells = vec![0; 64];
        cells[2 * 8 + 3] = obstacle;
        world
            .data_mut()
            .passability
            .insert_test_map("test", 8, 8, cells);
        // Act
        let result = advance_navigation(&mut route, &mut player, &world, 40);
        // Assert
        assert_eq!(result, expected, "obstacle={obstacle}, mounted={mounted}");
        assert_eq!(
            (player.location.x, player.location.y),
            if mounted && obstacle == LOW_OBST {
                (164, 80)
            } else {
                (160, 80)
            }
        );
    }
}

#[test]
fn a_passable_destination_does_not_allow_crossing_an_intervening_wall() {
    // Arrange: even a malformed internal cursor cannot jump through a wall.
    let mut map = PassabilityMap::new();
    map.insert_test_map("test", 8, 8, vec![0; 64]);
    let mut world = world(map);
    let mut player = PlayerState {
        location: xlqy3_shared::models::PlayerLocation { map: "test".into(), x: 160, y: 80, ..Default::default() },
        derived: xlqy3_shared::models::DerivedStats { speed: 10, ..Default::default() },
        ..Default::default()
    };
    let mut route = execution(&player, &world, (288, 80));
    route.waypoints = vec![(288, 80)];
    let mut cells = vec![0; 64];
    cells[2 * 8 + 3] = crate::passability::MAP_OBST;
    world
        .data_mut()
        .passability
        .insert_test_map("test", 8, 8, cells);
    // Act
    let mut result = NavigationAdvance::Progress;
    for frame in 1..=20 {
        result = advance_navigation(&mut route, &mut player, &world, frame * 40);
        if result != NavigationAdvance::Progress {
            break;
        }
    }
    // Assert
    assert_eq!(result, NavigationAdvance::Blocked);
    assert!(player.location.x < 192);
}
