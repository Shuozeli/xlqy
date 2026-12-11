//! Production map route lifecycle, not a simulated final-position assertion.
use super::*;
use std::time::Duration;
use xlqy3_shared::models::MotionStopReason;

mod retarget;

fn scene() -> (MapInstance, PassabilityMap) {
    let mut map = MapInstance::new("测试地图".into());
    let mut npc = instance("移动测试", "npc-spawn/motion/one");
    npc.entity_kind = EntityKind::Pet;
    npc.owner_name = "主人".into();
    npc.x = 160;
    npc.y = 80;
    npc.template_mut().speed = 2;
    map.npcs.push(npc);
    map.motion_time_ms = 10_000;
    let mut terrain = PassabilityMap::new();
    terrain.insert_test_map("测试地图", 16, 16, vec![0; 256]);
    (map, terrain)
}

fn start(map: &mut MapInstance, terrain: &PassabilityMap, target: (u16, u16)) {
    let route = chase_npc_to_position(
        &mut map.npcs[0],
        "测试地图",
        target.0,
        target.1,
        terrain,
        0,
        0,
        None,
    )
    .unwrap();
    map.install_npc_route(map.npcs[0].id.clone(), route);
}

fn advance(map: &mut MapInstance, terrain: &PassabilityMap, start: Instant, ms: u64) {
    map.advance_npc_routes(
        start + Duration::from_millis(ms),
        10_000 + ms,
        terrain,
        &HashSet::from(["主人".to_string()]),
    );
}

#[test]
fn route_start_publishes_run_and_typed_plan_without_moving_to_the_end() {
    // Arrange
    let (mut map, terrain) = scene();
    let mut events = map.observe();
    // Act
    start(&mut map, &terrain, (224, 80));
    // Assert
    assert_eq!((map.npcs[0].x, map.npcs[0].y), (160, 80));
    assert!(
        matches!(events.try_recv(), Ok(S2cMsg::NpcChanged { npc }) if npc.state == EntityState::Run)
    );
    assert!(
        matches!(events.try_recv(), Ok(S2cMsg::ActorMotionPlan { plan })
        if plan.from.x == 160 && plan.from.y == 80 && plan.speed == 2
        && plan.waypoints.last().is_some_and(|point| (point.x,point.y) == (224,80))
        && plan.server_started_at_ms == 10_000)
    );
    assert!(events.try_recv().is_err());
}

#[test]
fn debug_fixture_repositions_owned_actor_and_cancels_old_route() {
    // Arrange
    let (mut map, terrain) = scene();
    let id = map.npcs[0].id.clone();
    map.npcs[0].owned_target_id = "stale-target".into();
    start(&mut map, &terrain, (224, 80));

    // Act
    let reset = map.reset_debug_owned_actor_position(&id, 320, 144);

    // Assert
    assert!(reset);
    assert_eq!((map.npcs[0].x, map.npcs[0].y), (320, 144));
    assert_eq!(map.npcs[0].state, EntityState::Stand);
    assert_eq!(map.npcs[0].ai_timer, 0);
    assert!(map.npcs[0].owned_target_id.is_empty());
    assert!(map.npc_motion_plan(&id).is_none());
}

#[test]
fn debug_preview_chases_the_exact_fixture_target() {
    // Arrange
    let (mut map, _) = scene();
    map.npcs[0].spawn_id = "npc-spawn/debug-preview/actor".into();
    let mut rng = rand::rngs::mock::StepRng::new(11, 7);

    // Act
    let actual = active_npc_chase_offset(&map.npcs[0], &mut rng);

    // Assert
    assert_eq!(actual, (0, 0));
}

#[test]
fn short_route_publishes_stop_only_after_the_original_arrival_frame() {
    // Arrange
    let (mut map, terrain) = scene();
    let epoch = map.motion_clock;
    start(&mut map, &terrain, (224, 80));
    let mut events = map.observe();
    // Act
    let trace: Vec<_> = [39, 40, 40, 20, 640, 679, 680]
        .into_iter()
        .map(|ms| {
            advance(&mut map, &terrain, epoch, ms);
            (map.npcs[0].x, map.npcs[0].state)
        })
        .collect();
    // Assert
    assert_eq!(
        trace,
        vec![
            (160, EntityState::Run),
            (164, EntityState::Run),
            (164, EntityState::Run),
            (164, EntityState::Run),
            (224, EntityState::Run),
            (224, EntityState::Run),
            (224, EntityState::Stand)
        ]
    );
    assert!(matches!(
        events.try_recv(),
        Ok(S2cMsg::ActorMotionStopped {
            reason: MotionStopReason::Arrived,
            server_time_ms: 10_680,
            ..
        })
    ));
    assert!(
        matches!(events.try_recv(), Ok(S2cMsg::NpcChanged { npc }) if npc.state == EntityState::Stand)
    );
    assert!(events.try_recv().is_err());
    assert!(map.npc_routes.is_empty());
}

#[test]
fn interruption_cancels_without_restoring_old_position_or_action() {
    for case in 0..7 {
        // Arrange
        let (mut map, terrain) = scene();
        let epoch = map.motion_clock;
        start(&mut map, &terrain, (224, 80));
        match case {
            0 => {
                map.npcs[0].hp = 0;
                map.npcs[0].state = EntityState::Dead;
            }
            1 => map.npcs[0].state = EntityState::Attack,
            2 => map.npcs[0].x = 352,
            3 => {
                map.npcs[0].effects.timers[crate::effects::TIMER_FIXUP] = 1;
                map.npcs[0].state = EntityState::Stand;
            }
            4 => map.npcs[0].template_mut().speed = 0,
            5 => map.npcs[0].effects.timers[crate::effects::TIMER_FAINT] = 1,
            _ => map.npcs[0].owner_name = "离线主人".into(),
        }
        let x = map.npcs[0].x;
        let state = if case >= 4 {
            EntityState::Stand
        } else {
            map.npcs[0].state
        };
        let mut events = map.observe();
        // Act
        advance(&mut map, &terrain, epoch, 40);
        // Assert
        assert!(map.npc_routes.is_empty());
        assert_eq!(map.npcs[0].x, x);
        assert_eq!(map.npcs[0].state, state);
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::ActorMotionStopped {
                reason: MotionStopReason::ActorStateChanged,
                ..
            })
        ));
        assert!(
            matches!(events.try_recv(), Ok(S2cMsg::NpcChanged { npc }) if npc.state == state && npc.x == x)
        );
    }
}

#[test]
fn removed_actor_drops_its_route_without_publishing_a_ghost() {
    // Arrange
    let (mut map, terrain) = scene();
    let epoch = map.motion_clock;
    start(&mut map, &terrain, (224, 80));
    map.npcs.clear();
    let mut events = map.observe();
    // Act
    advance(&mut map, &terrain, epoch, 40);
    // Assert
    assert!(map.npc_routes.is_empty());
    assert!(events.try_recv().is_err());
}

#[test]
fn replan_stops_old_id_before_publishing_new_run_and_route() {
    // Arrange
    let (mut map, terrain) = scene();
    start(&mut map, &terrain, (224, 80));
    let old = map.next_npc_motion_id;
    let mut events = map.observe();
    // Act
    start(&mut map, &terrain, (160, 112));
    // Assert
    assert!(
        matches!(events.try_recv(), Ok(S2cMsg::ActorMotionStopped { movement_id, reason: MotionStopReason::Replanned, .. }) if movement_id == old)
    );
    assert!(
        matches!(events.try_recv(), Ok(S2cMsg::NpcChanged { npc }) if npc.state == EntityState::Run)
    );
    assert!(
        matches!(events.try_recv(), Ok(S2cMsg::ActorMotionPlan { plan }) if plan.movement_id > old)
    );
    assert_eq!(map.npc_routes.len(), 1);
}

#[test]
fn late_observer_plan_retains_original_origin_and_time_and_rejects_dead_actor() {
    // Arrange
    let (mut map, terrain) = scene();
    let epoch = map.motion_clock;
    start(&mut map, &terrain, (224, 80));
    advance(&mut map, &terrain, epoch, 200);
    let id = map.npcs[0].id.clone();
    // Act
    let plan = map.npc_motion_plan(&id);
    // Assert
    assert_eq!(map.npcs[0].x, 180);
    assert!(
        matches!(plan, Some(S2cMsg::ActorMotionPlan { plan }) if plan.from.x == 160 && plan.server_started_at_ms == 10_000)
    );
    assert!(map.npc_motion_plan("missing").is_none());
    map.npcs[0].hp = 0;
    assert!(map.npc_motion_plan(&id).is_none());
}

#[tokio::test]
async fn movement_clock_does_not_advance_world_timers_or_follow_calendar_jumps() {
    // Arrange
    let (mut map, terrain) = scene();
    let clock = engine_clock::controlled_clock_at(10_000);
    clock.pause().unwrap();
    map.motion_clock = clock.now();
    start(&mut map, &terrain, (224, 80));
    let mut world = validation_world();
    world.set_simulation_clock(clock.clone());
    world.data_mut().passability = terrain;
    world.maps.insert(map.name.clone(), map);
    let mut owner = PlayerState::default();
    owner.name = "主人".into();
    owner.location.map = "测试地图".into();
    world.online.insert(owner.name.clone(), owner);
    let world = crate::world::share(world);
    clock.advance(Duration::from_millis(40)).unwrap();
    // Act
    tick_npc_movement(&world).await;
    clock.set_unix_time_ms(1_000_000).unwrap();
    tick_npc_movement(&world).await;
    // Assert
    let w = world.lease().await;
    assert_eq!(w.maps["测试地图"].npcs[0].x, 164);
    assert_eq!(w.source_reward_timer_ticks, 0);
    assert_eq!(w.npc_map_ticks, 0);
}

fn owner(x: u16, y: u16) -> NpcPlayerSnapshot {
    NpcPlayerSnapshot {
        name: "主人".into(),
        map: "测试地图".into(),
        x,
        y,
        direction: 0,
        basic_attack_target: String::new(),
        life: 100,
        life_max: 100,
        dead: false,
        hidden: false,
    }
}

#[test]
fn both_owned_ai_kinds_start_short_chases_without_consuming_the_run_interval() {
    for kind in [EntityKind::Pet, EntityKind::Summon] {
        // Arrange
        let (mut map, terrain) = scene();
        map.npcs[0].entity_kind = kind;
        let mut target = instance("追击目标", "npc-spawn/motion/target");
        target.x = 288;
        target.y = 80;
        target.source_action = 1;
        let mut owner = owner(160, 80);
        owner.basic_attack_target = target.id.clone();
        map.npcs.push(target);
        let players = HashMap::from([(owner.name.clone(), owner)]);
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);
        // Act
        let attacks = map.process_owned_summon_ai(&players, &HashSet::new(), &terrain, &mut rng);
        // Assert
        assert!(attacks.is_empty());
        assert_eq!((map.npcs[0].x, map.npcs[0].y), (160, 80));
        assert_eq!(map.npcs[0].state, EntityState::Run);
        assert!(map.npc_motion_plan(&map.npcs[0].id).is_some());
    }
}

#[test]
fn enemy_ai_starts_a_route_instead_of_jump_advancing_one_second() {
    // Arrange
    let (mut map, terrain) = scene();
    let npc = &mut map.npcs[0];
    npc.entity_kind = EntityKind::Enemy;
    npc.owner_name.clear();
    npc.target_player = "主人".into();
    npc.active_ai = true;
    npc.target_kind = NpcTargetKind::Player;
    npc.ai_timer = 1;
    npc.template_mut().attack_interval_secs = 2;
    npc.template_mut().magic_count = 0;
    let owner = owner(288, 80);
    let players = HashMap::from([(owner.name.clone(), owner)]);
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);
    // Act
    let hits = map.process_active_npcs(&players, &terrain, &mut rng);
    // Assert
    assert!(hits.is_empty());
    assert_eq!((map.npcs[0].x, map.npcs[0].y), (160, 80));
    assert_eq!(map.npcs[0].state, EntityState::Run);
    assert!(map.npc_motion_plan(&map.npcs[0].id).is_some());
}

#[test]
fn entering_owner_leash_without_a_target_does_not_cancel_existing_follow_route() {
    // Arrange
    let (mut map, terrain) = scene();
    map.npcs[0].x = 600;
    start(&mut map, &terrain, (800, 80));
    let owner = owner(700, 80);
    let players = HashMap::from([(owner.name.clone(), owner)]);
    let old_id = map.next_npc_motion_id;
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);
    // Act
    let attacks = map.process_owned_summon_ai(&players, &HashSet::new(), &terrain, &mut rng);
    // Assert
    assert!(attacks.is_empty());
    assert_eq!(map.npcs[0].state, EntityState::Run);
    assert_eq!(map.next_npc_motion_id, old_id);
    assert!(map.npc_motion_plan(&map.npcs[0].id).is_some());
}

#[test]
fn route_messages_are_scoped_to_same_map_and_visible_or_local_actor() {
    // Arrange
    let (mut map, terrain) = scene();
    start(&mut map, &terrain, (224, 80));
    let plan = map.npc_motion_plan(&map.npcs[0].id).unwrap();
    let mut visible = SessionVisibility::new("主人", "测试地图", 160, 80, &map.alive_npcs());
    let mut hidden = SessionVisibility::new("其他人", "测试地图", 160, 80, &[]);
    // Act
    let accepted = visible.filter_map_event(plan.clone(), "测试地图", 160, 80);
    let wrong_map = visible.filter_map_event(plan.clone(), "别处", 160, 80);
    let unknown_actor = hidden.filter_map_event(plan, "测试地图", 160, 80);
    // Assert
    assert!(accepted.is_some());
    assert!(wrong_map.is_none());
    assert!(unknown_actor.is_none());
}

#[tokio::test]
async fn every_entity_introduction_writes_flatbuffer_projection_before_its_active_path() {
    for mode in 0..3 {
        // Arrange
        let (mut map, terrain) = scene();
        start(&mut map, &terrain, (224, 80));
        let view = npc_view(&map.npcs[0]);
        let id = view.id.clone();
        let projection = match mode {
            0 => S2cMsg::NpcSpawned { npc: view },
            1 => S2cMsg::NpcVisibility {
                map_id: "测试地图".into(),
                origin_x: 160,
                origin_y: 80,
                npcs: vec![view],
                items: vec![],
            },
            _ => S2cMsg::EnterMap {
                map_id: "测试地图".into(),
                x: 160,
                y: 80,
                direction: None,
                npcs: vec![view],
                items: vec![],
                pk_mode: 1,
                portals: vec![],
            },
        };
        let expected = xlqy3_shared::encode::encode_s2c(&projection);
        let mut world = validation_world();
        world.maps.insert(map.name.clone(), map);
        let world = crate::world::share(world);
        let mut output = crate::session::Out::new();
        // Act
        crate::session::npc_motion::write_projection(&world, "测试地图", &mut output, projection)
            .await
            .unwrap();
        // Assert
        let wire = crate::session::outgoing::wire_bytes(&output);
        let mut reader = wire.as_slice();
        let first = xlqy3_shared::codec::read_frame(&mut reader).await.unwrap();
        assert_eq!(first, expected);
        let path = xlqy3_shared::codec::read_frame(&mut reader).await.unwrap();
        assert!(matches!(xlqy3_shared::encode::decode_s2c(&path).unwrap(),
            S2cMsg::ActorMotionPlan { plan } if plan.actor_id == id && plan.server_started_at_ms == 10_000));
        assert!(reader.is_empty());
    }
}

#[tokio::test]
async fn projection_replay_does_not_leak_paths_for_unintroduced_or_wrong_map_actors() {
    // Arrange
    let (mut map, terrain) = scene();
    start(&mut map, &terrain, (224, 80));
    let mut unknown = npc_view(&map.npcs[0]);
    unknown.id = "not-introduced".into();
    let wrong_map = S2cMsg::EnterMap {
        map_id: "别处".into(),
        x: 160,
        y: 80,
        direction: None,
        npcs: map.alive_npcs(),
        items: vec![],
        pk_mode: 1,
        portals: vec![],
    };
    let mut world = validation_world();
    world.maps.insert(map.name.clone(), map);
    let world = crate::world::share(world);
    // Act
    let hidden = crate::session::npc_motion::plans_for_projection(
        &world,
        "测试地图",
        &S2cMsg::NpcSpawned { npc: unknown },
    )
    .await;
    let cross_map =
        crate::session::npc_motion::plans_for_projection(&world, "测试地图", &wrong_map).await;
    // Assert
    assert!(hidden.is_empty());
    assert!(cross_map.is_empty());
}

async fn wait_world(world: &SharedWorld, condition: impl Fn(&World) -> bool) {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if condition(&*world.lease().await) {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("controlled scheduler did not reach expected boundary");
}

#[tokio::test]
async fn production_scheduler_keeps_world_ai_at_one_hz_while_movement_runs_at_25_hz() {
    // Arrange
    let clock = engine_clock::controlled_clock_at(10_000);
    clock.pause().unwrap();
    clock.set_unix_time_ms(10_000).unwrap();
    let mut world = validation_world();
    world.set_simulation_clock(clock.clone());
    world
        .maps
        .insert("测试地图".into(), MapInstance::new("测试地图".into()));
    let world = crate::world::share(world);
    let task = tokio::spawn(tick_loop(
        world.clone(),
        "unused-before-minute-boundary".into(),
        crate::session::tick_hooks(),
    ));
    wait_world(&world, |w| w.source_reward_timer_ticks == 1).await;
    // Act
    clock.advance(Duration::from_millis(960)).unwrap();
    wait_world(&world, |w| w.maps["测试地图"].motion_time_ms == 10_960).await;
    let before_second = world.lease().await.source_reward_timer_ticks;
    clock.advance(Duration::from_millis(40)).unwrap();
    wait_world(&world, |w| w.source_reward_timer_ticks == 2).await;
    task.abort();
    // Assert
    assert_eq!(before_second, 1);
    assert_eq!(world.lease().await.npc_map_ticks, 2);
}

#[tokio::test]
async fn the_world_tick_runs_on_the_world_owner() {
    // Arrange
    let clock = engine_clock::controlled_clock_at(10_000);
    clock.pause().unwrap();
    let mut world = validation_world();
    world.set_simulation_clock(clock.clone());
    let world = crate::world::share(world);

    // Act
    let task = tokio::spawn(tick_loop(
        world.clone(),
        "unused".into(),
        crate::session::tick_hooks(),
    ));
    wait_world(&world, |w| w.source_reward_timer_ticks == 1).await;
    let posted = world.run(|w, _| w.source_reward_timer_ticks).await;
    task.abort();

    // Assert: the owner ran the frame as its tick and runs posted jobs.
    assert_eq!(posted, Ok(1));
    assert!(world.stats().ticks() >= 1);
}

#[tokio::test]
async fn the_daily_task_reward_clear_waits_for_a_held_script_gate() {
    // Arrange: a task reward on record and the gate held by a character.
    let mut world = validation_world();
    world
        .source_death_scripts
        .record_task_reward("甲", "任务", 1, 0, 0, 0);
    let world = crate::world::share(world);
    let _owner = world.start(None).unwrap();
    let gate = crate::script_gate::acquire(&world, "甲").await;

    // Act
    world
        .run(|w, ctx| clear_task_rewards_when_free(w, ctx))
        .await
        .unwrap();
    let while_held = world
        .run(|w, _| w.source_death_scripts.task_reward_count())
        .await
        .unwrap();
    drop(gate);
    let after_release = world
        .run(|w, _| w.source_death_scripts.task_reward_count())
        .await
        .unwrap();

    // Assert
    assert_eq!(while_held, 1);
    assert_eq!(after_release, 0);
}

#[test]
fn debug_frames_are_acknowledged_once_the_tick_work_they_started_is_done() {
    // Arrange: a storage request in flight.
    let mut phase = DebugWorldTickPhase::default();
    let now = Instant::now();
    phase.work_started();

    // Act: two frames run, one with the decision pass, then the work ends.
    phase.frame_ran(now, Some(now), true);
    phase.frame_ran(now, Some(now), false);
    let during = (phase.completed_frames, phase.completed_ai_passes);
    phase.work_finished();

    // Assert
    assert_eq!(during, (0, 0));
    assert_eq!((phase.completed_frames, phase.completed_ai_passes), (2, 1));
}
