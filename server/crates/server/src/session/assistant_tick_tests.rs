//! Exercise the actual session tick with an in-memory world and paused clock.
//! No sockets, database connection, renderer or existing preview is used.
#![cfg(test)]

use super::handle_assistant_tick;
use crate::{
    assistant::{self, ActivityConfig, ActivityKind, Config, NavigationExecution, Phase, Runtime},
    world::{SessionVisibility, SharedWorld, World},
};
use std::{collections::HashMap, time::Duration};
use tokio::sync::mpsc;
use xlqy3_shared::models::{
    AssistantRuntimePhase, EntityInteraction, EntityKind, EntityState, FloorItem, ItemSlot,
    NpcTemplate, PlayerState, S2cMsg,
};

const START_MS: u64 = 1_000_000;

#[tokio::test]
async fn completed_pursuit_route_keeps_target_without_reporting_an_obstacle() {
    // Arrange: the server planned a chase; the NPC moved after that plan.
    let (mut player, world) = fixture(500);
    let target_id;
    {
        let mut w = world.lease().await;
        w.data_mut().npc_templates.insert(
            "moving-enemy".into(),
            xlqy3_shared::models::NpcTemplate {
                name: "moving-enemy".into(),
                source_class: 4,
                life_max: 100,
                ..Default::default()
            }
            .into(),
        );
        w.spawn_map(
            &player.location.map,
            &[("moving-enemy".into(), 1, 800, 100)],
        );
        let npc = &mut w.maps.get_mut(&player.location.map).unwrap().npcs[0];
        npc.x = 224;
        npc.y = 112;
        target_id = npc.id.clone();
        let runtime = &w.assistant_runtimes[&player.name];
        let intent = assistant::Intent::NavigateToEntity {
            run_id: runtime.run_id,
            revision: runtime.revision,
            navigation_id: runtime.pending_navigation_id.unwrap(),
            activity: ActivityKind::Combat,
            target_entity_id: target_id.clone(),
            desired_range_x: 0,
            desired_range_y: 0,
            desired_distance: None,
        };
        let (mut route, _) = assistant::plan_navigation(&player, &w, &intent, 2, START_MS).unwrap();
        let endpoint = *route.waypoints.last().unwrap();
        // Resume at the completed route cursor, not at the NPC's new position.
        (player.location.x, player.location.y) = endpoint;
        route.waypoint_index = route.waypoints.len();
        player.motion.move_running = true;
        player.actor.entity_state = EntityState::Run;
        w.assistant_navigations.insert(player.name.clone(), route);
        let npc = &mut w.maps.get_mut(&player.location.map).unwrap().npcs[0];
        npc.x = 800;
        let runtime = w.assistant_runtimes.get_mut(&player.name).unwrap();
        runtime.target = Some(assistant::TargetLease {
            entity_id: target_id.clone(),
            activity: ActivityKind::Combat,
            acquired_at_ms: START_MS,
            last_observed_at_ms: START_MS,
        });
        w.online.insert(player.name.clone(), player.clone());
    }
    let endpoint = (player.location.x, player.location.y);
    let mut map_events = world.lease().await.maps[&player.location.map].observe();
    let mut revision = 0;
    // Act: one real session tick, before the next admitted decision callback.
    let messages = step(&mut player, &world, &mut revision).await;
    // Assert: Arrived describes the emitted route, not combat range readiness.
    assert!(
        messages.iter().any(|message| matches!(
            message,
            S2cMsg::ActorMotionStopped {
                reason: xlqy3_shared::models::MotionStopReason::Arrived,
                ..
            }
        )),
        "{messages:?}"
    );
    assert!(messages.iter().all(|message| !matches!(
        message,
        S2cMsg::ActorMotionStopped {
            reason: xlqy3_shared::models::MotionStopReason::Blocked,
            ..
        }
    )));
    assert!(
        std::iter::from_fn(|| map_events.try_recv().ok())
            .any(|event| matches!(event, S2cMsg::ActorMotionStopped { .. })),
        "nearby players must receive the assistant's route completion"
    );
    assert_eq!((player.location.x, player.location.y), endpoint);
    assert_eq!(player.actor.entity_state, EntityState::Stand);
    assert!(!player.motion.move_running);
    let w = world.lease().await;
    let runtime = &w.assistant_runtimes[&player.name];
    assert_eq!(runtime.target.as_ref().unwrap().entity_id, target_id);
    assert_eq!(runtime.phase, Phase::Searching);
    assert!(runtime.pending_navigation_id.is_none());
    assert!(!runtime
        .statistics
        .failures
        .contains_key("navigation-unreachable"));
    assert!(!w.assistant_navigations.contains_key(&player.name));
}

#[tokio::test]
async fn legitimate_corner_step_does_not_emit_blocked_or_discard_the_live_route() {
    // Arrange: real session callback, source path, and a blocked orthogonal cell.
    let (mut player, world) = fixture(224);
    player.location.x = 188;
    player.location.y = 66;
    player.derived.speed = 2;
    {
        let mut world = world.lease().await;
        let mut cells = vec![0; 64 * 64];
        cells[2 * 64 + 3] = crate::passability::MAP_OBST;
        world
            .data_mut()
            .passability
            .insert_test_map(&player.location.map, 64, 64, cells);
        let path = world
            .data
            .passability
            .find_source_path(
                &player.location.map,
                player.location.x,
                player.location.y,
                224,
                48,
                false,
            )
            .unwrap();
        let route = world.assistant_navigations.get_mut(&player.name).unwrap();
        route.fixed_destination = Some(path.effective_end);
        route.waypoints = path.waypoints;
        route.speed = 2;
        world.online.insert(player.name.clone(), player.clone());
    }
    let mut revision = 0;
    // Act: two movement frames in the normal 100 ms callback.
    let messages = step(&mut player, &world, &mut revision).await;
    // Assert: decoded wire output must not falsely cancel the motion plan.
    assert_eq!((player.location.x, player.location.y), (196, 62));
    assert!(player.motion.move_running);
    assert_eq!(player.actor.entity_state, EntityState::Run);
    assert!(messages
        .iter()
        .all(|message| !matches!(message, S2cMsg::ActorMotionStopped { .. })));
    let world = world.lease().await;
    assert!(world.assistant_navigations.contains_key(&player.name));
    let online = &world.online[&player.name];
    assert_eq!((online.location.x, online.location.y), (196, 62));
    assert!(world.assistant_runtimes[&player.name]
        .pending_navigation_id
        .is_some());
}

#[tokio::test]
async fn assistant_combat_approach_does_not_stop_at_the_rectangular_corner() {
    // Arrange: a 400x200 rectangle contains a point outside source distance 400.
    let (mut player, world) = fixture(500);
    {
        let mut world = world.lease().await;
        let navigation = world.assistant_navigations.get_mut(&player.name).unwrap();
        navigation.fixed_destination = Some((500, 300));
        navigation.waypoints = vec![(500, 300)];
        navigation.desired_range_x = 400;
        navigation.desired_range_y = 200;
        navigation.desired_distance = Some(400);
    }
    let mut revision = 0;
    // Act / Assert: first four 100ms ticks must keep moving, not declare arrival.
    for (x, y) in [(120, 110), (150, 125), (170, 135), (200, 150)] {
        let messages = step(&mut player, &world, &mut revision).await;
        assert_eq!((player.location.x, player.location.y), (x, y));
        assert!(messages
            .iter()
            .all(|message| matches!(message, S2cMsg::AssistantSnapshot { .. })));
        assert!(world
            .lease()
            .await
            .assistant_navigations
            .contains_key(&player.name));
    }
    // Act / Assert: on the twelfth movement frame the source ellipse is entered.
    let messages = step(&mut player, &world, &mut revision).await;
    assert_eq!((player.location.x, player.location.y), (220, 160));
    assert!(matches!(
        messages.as_slice(),
        [
            S2cMsg::ActorMotionStopped {
                reason: xlqy3_shared::models::MotionStopReason::Arrived,
                ..
            },
            S2cMsg::AssistantSnapshot { .. }
        ]
    ));
    assert!(!world
        .lease()
        .await
        .assistant_navigations
        .contains_key(&player.name));
}

fn fixture(destination_x: u16) -> (PlayerState, SharedWorld) {
    let player = PlayerState {
        name: "助手节奏测试".into(),
        // OnRun reads the player's live speed each frame; match the active
        // route's speed below so each 40 ms frame advances ten x units.
        // This fixture installs an already-active source route below. In
        // KmNpc::SetObst, NPC_RUN clears the actor's own on-foot obstacle;
        // leaving this SPC in Stand would block same-cell waypoints at 120.
        location: xlqy3_shared::models::PlayerLocation {
            map: "测试地图".into(),
            x: 100,
            y: 100,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 100,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 100,
            speed: 5,
            ..Default::default()
        },
        actor: xlqy3_shared::models::ActorState {
            entity_state: EntityState::Run,
            ..Default::default()
        },
        motion: xlqy3_shared::models::MotionRuntime {
            move_running: true,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(&player.location.map, 64, 64, vec![0; 64 * 64]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    world.simulation_clock = engine_clock::controlled_clock_at(START_MS);
    world.simulation_clock.pause().unwrap();
    world.online.insert(player.name.clone(), player.clone());
    world.maps.insert(
        player.location.map.clone(),
        crate::world::MapInstance::new(player.location.map.clone()),
    );
    let mut runtime = Runtime::default();
    runtime
        .start_at(
            7,
            0,
            Config {
                activities: vec![ActivityConfig {
                    kind: ActivityKind::Combat,
                    enabled: true,
                    filter: Default::default(),
                }],
                attack_skills: Vec::new(),
                support_skills: Vec::new(),
            },
            START_MS,
        )
        .unwrap();
    let observation = assistant::observe_world(&player, &world);
    let first = runtime.tick(
        START_MS,
        &observation.player,
        &observation.targets,
        &observation.skills,
    );
    assert!(matches!(
        first.as_slice(),
        [assistant::Intent::NavigateToRoam { .. }]
    ));
    let navigation_id = runtime
        .pending_navigation_id
        .expect("initial decision requests roam");
    world.assistant_navigations.insert(
        player.name.clone(),
        NavigationExecution {
            movement_id: 1,
            reaffirm_seq: 0,
            navigation_id,
            run_id: runtime.run_id,
            runtime_revision: runtime.revision,
            map_id: player.location.map.clone(),
            target_entity_id: String::new(),
            route_destination: (destination_x, 100),
            pending_destination: None,
            fixed_destination: Some((destination_x, 100)),
            desired_range_x: 0,
            desired_range_y: 0,
            desired_distance: None,
            waypoints: vec![(destination_x, 100)],
            waypoint_index: 0,
            last_accepted_checkpoint: (player.location.x, player.location.y),
            last_advanced_at_ms: START_MS,
            speed: 5,
            presentation_replan: None,
        },
    );
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    (player, crate::world::share(world))
}

async fn step(player: &mut PlayerState, world: &SharedWorld, revision: &mut i64) -> Vec<S2cMsg> {
    let mut visibility = SessionVisibility::new(
        &player.name,
        &player.location.map,
        player.location.x,
        player.location.y,
        &[],
    );
    step_with_visibility(player, world, revision, &mut visibility).await
}

async fn step_with_visibility(
    player: &mut PlayerState,
    world: &SharedWorld,
    revision: &mut i64,
    visibility: &mut SessionVisibility,
) -> Vec<S2cMsg> {
    world
        .lease()
        .await
        .simulation_clock
        .advance(Duration::from_millis(100))
        .unwrap();
    let mut bytes = crate::session::Out::new();
    handle_assistant_tick(
        "tick-test",
        revision,
        player,
        world,
        "invalid://no-storage-in-this-test",
        &mut bytes,
        &mut None,
        visibility,
    )
    .await
    .unwrap();
    let messages = crate::session::outgoing::game_messages(&bytes);
    messages
}

fn approaching_source_refresh_fixture(start_x: u16) -> (PlayerState, SharedWorld) {
    let (mut player, world) = fixture(800);
    player.location.x = start_x;
    let mut guard = world.try_lease().expect("fresh fixture is not in use");
    guard
        .data_mut()
        .passability
        .insert_test_map(&player.location.map, 128, 64, vec![0; 128 * 64]);
    guard.online.insert(player.name.clone(), player.clone());
    drop(guard);
    (player, world)
}

#[tokio::test]
async fn assistant_motion_refreshes_npcs_and_preserves_rejected_floor_items() {
    // Arrange: x=202 is within the 112-unit (50% 画面缩放-covering) refresh
    // threshold from origin 100. The next 100 ms moves to x=222, where a new
    // NPC (1 100 px from the origin, 978 px from x=222) is in view.
    let (mut player, world) = approaching_source_refresh_fixture(202);
    let target_id;
    let drop_id = "drop/locally-rejected";
    let mut visibility;
    {
        let mut w = world.lease().await;
        w.data_mut().npc_templates.insert(
            "newly-near-enemy".into(),
            NpcTemplate {
                name: "newly-near-enemy".into(),
                entity_kind: EntityKind::Enemy,
                interaction: EntityInteraction::PassiveAttack,
                source_action: 1,
                life_max: 100,
                ..Default::default()
            }
            .into(),
        );
        w.spawn_map(
            &player.location.map,
            &[("newly-near-enemy".into(), 1, 1_200, 100)],
        );
        let map = w.maps.get_mut(&player.location.map).unwrap();
        target_id = map.npcs[0].id.clone();
        let item = FloorItem {
            id: drop_id.into(),
            item: ItemSlot {
                name: "狼皮".into(),
                quantity: 1,
                ..ItemSlot::default()
            },
            x: 650,
            y: 100,
            owner: String::new(),
            protect_ticks: 0,
            life_ticks: 90,
        };
        let item_view = crate::world::floor_item_view(&item);
        map.floor_items.push(item);
        visibility = SessionVisibility::new_with_items(
            &player.name,
            &player.location.map,
            crate::world::ClientView::player_centred(100, 100),
            &[],
            &[item_view],
        );
    }
    assert!(!visibility.needs_refresh(&player.location.map, player.location.x, player.location.y));
    assert!(!visibility.source_npc_visible(&player.location.map, &target_id));
    assert!(visibility
        .suppress_floor_item(&player.location.map, drop_id)
        .is_some());

    // Act: run the actual session tick, not just the visibility helper.
    let messages = step_with_visibility(&mut player, &world, &mut 0, &mut visibility).await;

    // Assert: the complete projection arrives on the crossing tick, the
    // assistant's observation sees the introduced NPC, and local item removal
    // survives this ordinary near-list replacement.
    assert_eq!((player.location.x, player.location.y), (222, 100));
    assert!(
        messages.iter().any(|message| matches!(
            message,
            S2cMsg::NpcVisibility { origin_x: 222, npcs, items, .. }
                if npcs.iter().any(|npc| npc.id == target_id)
                    && items.iter().all(|item| item.id != drop_id)
        )),
        "{messages:?}"
    );
    assert!(visibility.source_npc_visible(&player.location.map, &target_id));
    assert!(visibility
        .source_floor_items(&player.location.map)
        .is_empty());
    let w = world.lease().await;
    let observation = super::assistant_pickup::observe(&player, &w, &visibility);
    assert!(observation
        .targets
        .iter()
        .any(|target| target.entity_id == target_id));
}

#[tokio::test]
async fn assistant_motion_does_not_refresh_before_source_half_window_threshold() {
    // Arrange: two source movement frames land exactly on 100 + 112.
    let (mut player, world) = approaching_source_refresh_fixture(192);
    let mut visibility = SessionVisibility::new(&player.name, &player.location.map, 100, 100, &[]);

    // Act
    let messages = step_with_visibility(&mut player, &world, &mut 0, &mut visibility).await;

    // Assert: no premature full near-list replacement.
    assert_eq!((player.location.x, player.location.y), (212, 100));
    assert!(!visibility.needs_refresh(&player.location.map, player.location.x, player.location.y));
    assert!(messages
        .iter()
        .all(|message| !matches!(message, S2cMsg::NpcVisibility { .. })));
}

#[tokio::test]
async fn assistant_navigation_advances_each_100ms_between_decisions() {
    // Arrange
    let (mut player, world) = fixture(300);
    let mut revision = 0;
    // Act
    let first = step(&mut player, &world, &mut revision).await;
    // Assert: 100ms contains two 40ms movement frames at ten x units each.
    assert_eq!((player.location.x, player.location.y), (120, 100));
    assert!(
        matches!(
            first.as_slice(),
            [S2cMsg::AssistantSnapshot {
                run_id: 7,
                phase: AssistantRuntimePhase::Pursuing,
                ..
            }]
        ),
        "{first:?}"
    );
    assert!(player.motion.move_running);
    assert_eq!(player.actor.entity_state, EntityState::Run);
    assert_eq!(revision, 1);
    assert_eq!(world.lease().await.online[&player.name].location.x, 120);

    // Act / Assert: the remaining 20ms carries into the next three frames.
    let second = step(&mut player, &world, &mut revision).await;
    assert_eq!((player.location.x, player.location.y), (150, 100));
    assert!(
        matches!(
            second.as_slice(),
            [S2cMsg::AssistantSnapshot {
                run_id: 7,
                phase: AssistantRuntimePhase::Pursuing,
                ..
            }]
        ),
        "{second:?}"
    );
    assert_eq!(revision, 2);
    let world = world.lease().await;
    assert_eq!(world.assistant_navigations[&player.name].navigation_id, 1);
    assert_eq!(
        world.assistant_runtimes[&player.name].pending_navigation_id,
        Some(1)
    );
}

#[tokio::test]
async fn waypoint_retarget_replaces_the_browser_motion_plan_without_restarting_run() {
    // Arrange: a deferred DoRun destination waits behind one old-path
    // waypoint. This uses the real session tick and encoded owner messages.
    let (mut player, world) = fixture(300);
    {
        let mut world = world.lease().await;
        let route = world.assistant_navigations.get_mut(&player.name).unwrap();
        route.route_destination = (300, 100);
        route.pending_destination = Some((120, 200));
        route.fixed_destination = Some((300, 100));
        route.waypoints = vec![(120, 100), (300, 100)];
        route.waypoint_index = 0;
        route.last_advanced_at_ms = START_MS;
    }
    let mut map_events = world.lease().await.maps[&player.location.map].observe();
    let mut revision = 0;
    let first = step(&mut player, &world, &mut revision).await;
    assert_eq!((player.location.x, player.location.y), (120, 100));
    assert!(first
        .iter()
        .all(|message| !matches!(message, S2cMsg::ActorMotionStopped { .. })));

    // Act: OnRun consumes the old waypoint and applies m_Dest.
    let second = step(&mut player, &world, &mut revision).await;

    // Assert: the owner first retires plan 1, then receives plan 2 from the
    // exact waypoint. No fresh C2s Run or rollback-origin reset is involved.
    let stopped = second.iter().position(|message| {
        matches!(
            message,
            S2cMsg::ActorMotionStopped {
                movement_id: 1,
                reason: xlqy3_shared::models::MotionStopReason::Replanned,
                position,
                ..
            } if (position.x, position.y) == (120, 100)
        )
    });
    let planned = second.iter().position(|message| {
        matches!(
            message,
            S2cMsg::ActorMotionPlan { plan }
                if plan.movement_id == 2
                    && (plan.from.x, plan.from.y) == (120, 100)
                    && plan.waypoints.last().is_some_and(|point| (point.x, point.y) == (96, 208))
        )
    });
    assert!(stopped.is_some(), "{second:?}");
    assert!(planned.is_some(), "{second:?}");
    assert!(stopped < planned);
    let peer_motion = std::iter::from_fn(|| map_events.try_recv().ok())
        .filter(|event| {
            matches!(
                event,
                S2cMsg::ActorMotionStopped { .. } | S2cMsg::ActorMotionPlan { .. }
            )
        })
        .collect::<Vec<_>>();
    assert!(
        matches!(
            peer_motion.as_slice(),
            [
                S2cMsg::ActorMotionStopped { movement_id: 1, .. },
                S2cMsg::ActorMotionPlan { plan }
            ] if plan.movement_id == 2
        ),
        "{peer_motion:?}"
    );
    let world = world.lease().await;
    let route = &world.assistant_navigations[&player.name];
    assert_eq!(route.movement_id, 2);
    assert_eq!(route.route_destination, (120, 200));
}

#[tokio::test]
async fn waypoint_replan_relays_stop_then_new_plan_to_distant_same_map_teammate_only() {
    // Arrange: settle the original route at its deferred waypoint, with one
    // distant same-map teammate and two negative delivery controls.
    let (mut player, world) = fixture(300);
    let (mut teammate, mut other_map, mut nonteam) = {
        let mut world = world.lease().await;
        let route = world.assistant_navigations.get_mut(&player.name).unwrap();
        route.route_destination = (300, 100);
        route.pending_destination = Some((120, 200));
        route.fixed_destination = Some((300, 100));
        route.waypoints = vec![(120, 100), (300, 100)];
        route.waypoint_index = 0;
        route.last_advanced_at_ms = START_MS;
        world.parties.create(&player).expect("source party");
        let mut receivers = Vec::new();
        for (name, map, is_teammate) in [
            ("远队友", player.location.map.as_str(), true),
            ("异图队友", "别图", true),
            ("远非队友", player.location.map.as_str(), false),
        ] {
            let peer = PlayerState {
                name: name.into(),
                location: xlqy3_shared::models::PlayerLocation {
                    map: map.into(),
                    x: 5_000,
                    y: 100,
                    ..Default::default()
                },
                ..PlayerState::default()
            };
            if is_teammate {
                world
                    .parties
                    .accept_invite(&player.name, &peer)
                    .expect("existing teammate");
            }
            world.online.insert(name.into(), peer);
            let (sender, receiver) = mpsc::unbounded_channel();
            world.mailboxes.messages.attach(name.into(), sender);
            receivers.push(receiver);
        }
        (
            receivers.remove(0),
            receivers.remove(0),
            receivers.remove(0),
        )
    };
    let mut revision = 0;
    let first = step(&mut player, &world, &mut revision).await;
    assert_eq!((player.location.x, player.location.y), (120, 100));
    assert!(first
        .iter()
        .all(|message| !matches!(message, S2cMsg::ActorMotionStopped { .. })));

    // Act
    let owner_messages = step(&mut player, &world, &mut revision).await;

    // Assert: direct source team relay has the same ordered movement IDs as
    // the owner's committed replacement, with no cross-map/nonteam leakage.
    assert!(matches!(
        (teammate.try_recv(), teammate.try_recv()),
        (Ok(S2cMsg::ActorMotionStopped { movement_id: 1, .. }),
         Ok(S2cMsg::ActorMotionPlan { plan })) if plan.movement_id == 2
    ));
    assert!(teammate.try_recv().is_err());
    assert!(other_map.try_recv().is_err());
    assert!(nonteam.try_recv().is_err());
    assert!(owner_messages.iter().any(
        |message| matches!(message, S2cMsg::ActorMotionPlan { plan } if plan.movement_id == 2)
    ));
}

#[tokio::test]
async fn assistant_arrival_is_processed_before_the_next_decision() {
    // Arrange: the previous source frame rendered the terminal waypoint.
    // OnRun sends its Pos and calls DoStand on this next frame, before the
    // Assistant's next decision callback.
    let (mut player, world) = fixture(120);
    {
        let mut w = world.lease().await;
        let epoch = w.simulation_clock.now();
        w.movement_timer_epoch = epoch;
        crate::movement::reset_runtime(&mut player, epoch, epoch);
        assert_eq!(
            crate::movement::begin_run(&mut player, 5),
            crate::movement::RunStart::Started
        );
        player.location.x = 120;
        w.online.insert(player.name.clone(), player.clone());
    }
    // Act
    let messages = step(&mut player, &world, &mut 0).await;
    // Assert: stop is delivered now, with no replacement roam in this second.
    assert_eq!((player.location.x, player.location.y), (120, 100));
    assert!(!player.motion.move_running);
    assert_eq!(player.actor.entity_state, EntityState::Stand);
    assert_eq!(player.motion.move_checkpoints, 1);
    assert!(
        matches!(
            messages.as_slice(),
            [
                S2cMsg::ActorMotionStopped {
                    movement_id: 1,
                    reason: xlqy3_shared::models::MotionStopReason::Arrived,
                    server_time_ms: 1_000_100,
                    ..
                },
                S2cMsg::AssistantSnapshot {
                    run_id: 7,
                    phase: AssistantRuntimePhase::Searching,
                    ..
                }
            ]
        ),
        "{messages:?}"
    );
    let world = world.lease().await;
    assert!(!world.assistant_navigations.contains_key(&player.name));
    let runtime = &world.assistant_runtimes[&player.name];
    assert!(runtime.pending_navigation_id.is_none());
    assert_eq!(runtime.phase, Phase::Searching);
}

#[tokio::test]
async fn rejected_waypoint_rolls_back_and_retires_only_the_owned_route() {
    // Arrange: the client has rendered the terminal waypoint, but its Pos is
    // sent on the next OnRun frame after this second's speed budget is spent.
    let (mut player, world) = fixture(120);
    {
        let mut w = world.lease().await;
        let epoch = w.simulation_clock.now();
        w.movement_timer_epoch = epoch;
        crate::movement::reset_runtime(&mut player, epoch, epoch);
        assert_eq!(
            crate::movement::begin_run(&mut player, 5),
            crate::movement::RunStart::Started
        );
        player.motion.move_checkpoints = 5;
        player.location.x = 120;
        w.online.insert(player.name.clone(), player.clone());
    }

    // Act
    let messages = step(&mut player, &world, &mut 0).await;

    // Assert: RecvSpcPos corrects to the latest Run origin, consumes no extra
    // credit, and the Web owner retires this physical route without stopping
    // Assistant.m_Running.
    assert_eq!((player.location.x, player.location.y), (100, 100));
    assert_eq!(player.motion.move_checkpoints, 5);
    assert_eq!(player.actor.entity_state, EntityState::Stand);
    assert!(!player.motion.move_running);
    assert!(messages.iter().any(|message| matches!(
        message,
        S2cMsg::MoveResult {
            x: 100,
            y: 100,
            accepted: false
        }
    )));
    assert!(messages.iter().any(|message| matches!(
        message,
        S2cMsg::ActorMotionStopped {
            reason: xlqy3_shared::models::MotionStopReason::ActorStateChanged,
            ..
        }
    )));
    let w = world.lease().await;
    assert!(!w.assistant_navigations.contains_key(&player.name));
    assert!(w.assistant_runtimes[&player.name]
        .pending_navigation_id
        .is_none());
    assert_ne!(w.assistant_runtimes[&player.name].phase, Phase::Idle);
    assert_eq!(
        (
            w.online[&player.name].location.x,
            w.online[&player.name].location.y
        ),
        (100, 100)
    );
}

#[tokio::test]
async fn assistant_action_completion_is_processed_before_the_next_decision() {
    // Arrange: emulate an accepted action whose player-side operation has ended.
    let (mut player, world) = fixture(300);
    {
        let mut world = world.lease().await;
        world.assistant_navigations.remove(&player.name);
        let runtime = world.assistant_runtimes.get_mut(&player.name).unwrap();
        runtime.pending_navigation_id = None;
        runtime.pending_action_id = Some(77);
        runtime.phase = Phase::AwaitingAction;
        runtime.current_skill_id = "completed-test-action".into();
    }
    // Act
    let messages = step(&mut player, &world, &mut 0).await;
    // Assert: correlated action is cleared immediately, no new intent yet.
    assert!(
        matches!(messages.as_slice(), [S2cMsg::AssistantSnapshot {
        run_id: 7, phase: AssistantRuntimePhase::Searching, current_skill_id, ..
    }] if current_skill_id.is_empty()),
        "{messages:?}"
    );
    let world = world.lease().await;
    let runtime = &world.assistant_runtimes[&player.name];
    assert!(runtime.pending_action_id.is_none());
    assert!(runtime.current_skill_id.is_empty());
    assert_eq!(runtime.phase, Phase::Searching);
    assert!(!world.assistant_navigations.contains_key(&player.name));
}
