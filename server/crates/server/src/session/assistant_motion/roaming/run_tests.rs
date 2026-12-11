use super::roam;
use crate::{
    assistant::{self, ActivityKind, Config, Intent, NavigationAdvance, Phase, Runtime},
    session::assistant_cast::SessionPort,
    world::{npc_view, SessionVisibility, World},
};
use std::collections::HashMap;
use tokio::sync::mpsc;
use xlqy3_shared::models::{
    EntityState, ItemContainer, ItemSlot, NpcTemplate, PendingItemUse, PlayerState, S2cMsg,
};

fn pending_item_use() -> PendingItemUse {
    PendingItemUse {
        container: ItemContainer::Bag,
        slot: 3,
        expected_item: ItemSlot {
            name: "土地符".into(),
            quantity: 1,
            ..ItemSlot::default()
        },
        script_file: "\\task\\物品\\土地符.txt".into(),
        ticks_remaining: 2,
    }
}

fn fixture() -> (
    crate::world::SharedWorld,
    PlayerState,
    SessionVisibility,
    Intent,
) {
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map("漫游走廊", 7, 1, vec![0; 7]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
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
    world.spawn_map("漫游走廊", &[("拦路怪".into(), 1, 224, 16)]);
    world.maps.get_mut("漫游走廊").unwrap().npcs[0].state = EntityState::Run;
    let player = PlayerState {
        name: "漫游者".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "漫游走廊".into(),
            x: 32,
            y: 16,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 100,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 100,
            speed: 2,
            ..Default::default()
        },
        actor: xlqy3_shared::models::ActorState {
            entity_state: EntityState::Run,
            ..Default::default()
        },
        motion: xlqy3_shared::models::MotionRuntime {
            move_running: true,
            move_run_start_x: 32,
            move_run_start_y: 16,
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
    runtime.phase = Phase::Pursuing;
    runtime.pending_navigation_id = Some(8);
    runtime.remember_roam_destination_for_test((288, 16));
    let intent = Intent::NavigateToRoam {
        run_id: runtime.run_id,
        revision: runtime.revision,
        navigation_id: 8,
        allow_auto_mount: false,
    };
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    let (route, _) = assistant::plan_roam_navigation(&player, &mut world, &intent, 55, 1_000)
        .expect("initial route");
    world
        .assistant_navigations
        .insert(player.name.clone(), route);
    world.next_assistant_movement_id = 55;
    world.online.insert(player.name.clone(), player.clone());
    let views = world.maps["漫游走廊"]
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
    (crate::world::share(world), player, visibility, intent)
}

#[tokio::test]
async fn fresh_assistant_run_publishes_a_route_to_visible_peers() {
    // Arrange: the owner receives its plan directly, while a nearby peer is
    // already subscribed to the map before source DoRun starts the route.
    let (world, mut player, mut owner_visibility, intent) = fixture();
    player.actor.entity_state = EntityState::Stand;
    player.motion.move_running = false;
    player.pending.pending_item_use = Some(pending_item_use());
    let (mut map_events, mut peer_visibility) = {
        let mut world = world.lease().await;
        world.data_mut().passability.insert_test_map(
            &player.location.map,
            16,
            16,
            vec![0; 16 * 16],
        );
        world.debug_random_seed = Some(0);
        world.assistant_navigations.remove(&player.name);
        world.online.insert(player.name.clone(), player.clone());
        let actor = crate::world::player_view(&player, &world.data);
        (
            world.maps[&player.location.map].observe(),
            SessionVisibility::new("旁观者", &player.location.map, 64, 16, &[actor]),
        )
    };
    let mut revision = 0;
    let mut map_rx = None;
    let mut port = SessionPort {
        account: "roam-parity",
        revision: &mut revision,
        player: &mut player,
        world: &world,
        storage_url: "invalid://no-storage",
        map_rx: &mut map_rx,
        visibility: &mut owner_visibility,
        response: crate::session::Out::new(),
    };

    // Act
    roam(&mut port, &intent, 2_000).await.unwrap();

    // Assert: source RecvSpcRun broadcasts to other players. The typed route
    // must be peer-visible without causing the owner to process a duplicate.
    assert!(!port.response.is_empty(), "fresh roam must have started");
    assert!(
        port.player.pending.pending_item_use.is_none(),
        "accepted first Run cancels item preparation"
    );
    assert!(world.lease().await.online[&port.player.name]
        .pending
        .pending_item_use
        .is_none());
    let events = std::iter::from_fn(|| map_events.try_recv().ok()).collect::<Vec<_>>();
    let plan = events
        .into_iter()
        .find(|event| matches!(event, S2cMsg::ActorMotionPlan { .. }))
        .expect("nearby peer must receive the assistant route");
    assert!(matches!(
        peer_visibility.filter_map_event(plan.clone(), &port.player.location.map, 64, 16),
        Some(S2cMsg::ActorMotionPlan { .. })
    ));
    assert!(port
        .visibility
        .filter_map_event(
            plan,
            &port.player.location.map,
            port.player.location.x,
            port.player.location.y,
        )
        .is_none());
}

#[tokio::test]
async fn fresh_assistant_run_relays_its_first_plan_to_distant_same_map_teammates_only() {
    // Arrange: source SendSpcToTeam has already introduced a distant teammate.
    // A non-teammate at the same distance and a teammate on another map must
    // not receive the assistant's initial DoRun packet.
    let (world, mut player, mut visibility, intent) = fixture();
    player.actor.entity_state = EntityState::Stand;
    player.motion.move_running = false;
    let (mut distant_team, mut distant_other_map, mut distant_nonteam) = {
        let mut world = world.lease().await;
        world.data_mut().passability.insert_test_map(
            &player.location.map,
            100,
            16,
            vec![0; 100 * 16],
        );
        world.assistant_navigations.remove(&player.name);
        world.online.insert(player.name.clone(), player.clone());
        world.parties.create(&player).expect("source party");
        let mut receivers = Vec::new();
        for (name, map, teammate) in [
            ("远队友", player.location.map.as_str(), true),
            ("异图队友", "别图", true),
            ("远非队友", player.location.map.as_str(), false),
        ] {
            let peer = PlayerState {
                name: name.into(),
                location: xlqy3_shared::models::PlayerLocation {
                    map: map.into(),
                    x: 5_000,
                    y: 16,
                    ..Default::default()
                },
                pools: xlqy3_shared::models::PlayerPools {
                    life: 100,
                    ..Default::default()
                },
                derived: xlqy3_shared::models::DerivedStats {
                    life_max: 100,
                    ..Default::default()
                },
                ..Default::default()
            };
            if teammate {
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
    let mut map_rx = None;
    let mut port = SessionPort {
        account: "distant-team-roam-parity",
        revision: &mut revision,
        player: &mut player,
        world: &world,
        storage_url: "invalid://no-storage",
        map_rx: &mut map_rx,
        visibility: &mut visibility,
        response: crate::session::Out::new(),
    };

    // Act: source RandomMove samples and begins one real Stand -> Run route.
    roam(&mut port, &intent, 2_000).await.unwrap();

    // Assert: the distant teammate gets precisely the owner's movement ID;
    // a map-wide broadcast alone cannot reach either distant session.
    let movement_id = world.lease().await.assistant_navigations[&port.player.name].movement_id;
    assert!(!port.response.is_empty(), "owner receives its first plan");
    assert!(matches!(
        distant_team.try_recv(),
        Ok(S2cMsg::ActorMotionPlan { plan })
            if plan.movement_id == movement_id
                && plan.actor_id == "entity/player/漫游者"
    ));
    assert!(distant_team.try_recv().is_err(), "one private team relay");
    assert!(distant_other_map.try_recv().is_err());
    assert!(distant_nonteam.try_recv().is_err());
}

#[tokio::test]
async fn distant_team_introduction_is_queued_before_the_first_assistant_route() {
    // Arrange: the actual application-acceptance path introduces a distant
    // same-map player; the source client must know that actor before DoRun.
    let (world, mut player, mut visibility, intent) = fixture();
    player.actor.entity_state = EntityState::Stand;
    player.motion.move_running = false;
    let mut teammate_events = {
        let mut world = world.lease().await;
        world.data_mut().passability.insert_test_map(
            &player.location.map,
            100,
            16,
            vec![0; 100 * 16],
        );
        world.assistant_navigations.remove(&player.name);
        // A fixed seed: the first RandomMove destination always yields a
        // route (an entropy-seeded draw occasionally gave none, and no plan).
        world.debug_random_seed = Some(7);
        world.online.insert(player.name.clone(), player.clone());
        world.parties.create(&player).expect("source party");
        let teammate = PlayerState {
            name: "远队友".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: player.location.map.clone(),
                x: 5_000,
                y: 16,
                ..Default::default()
            },
            ..Default::default()
        };
        world.online.insert(teammate.name.clone(), teammate.clone());
        world
            .pending_party_applications
            .insert(player.name.clone(), teammate.name.clone());
        let (sender, receiver) = mpsc::unbounded_channel();
        world
            .mailboxes
            .messages
            .attach(teammate.name.clone(), sender);
        receiver
    };
    let accepted =
        crate::session::assistant_team::accept_application(&mut player, &world, "远队友")
            .await
            .expect("source team application");
    assert!(matches!(accepted.last(), Some(S2cMsg::TeamUpdate { .. })));
    let mut revision = 0;
    let mut map_rx = None;
    let mut port = SessionPort {
        account: "distant-team-first-route-order",
        revision: &mut revision,
        player: &mut player,
        world: &world,
        storage_url: "invalid://no-storage",
        map_rx: &mut map_rx,
        visibility: &mut visibility,
        response: crate::session::Out::new(),
    };

    // Act
    roam(&mut port, &intent, 2_000).await.unwrap();

    // Assert: one channel preserves the source team update -> reciprocal
    // MapMpc introduction -> first Run plan order.
    assert!(matches!(
        teammate_events.try_recv(),
        Ok(S2cMsg::TeamUpdate { .. })
    ));
    // AcceptJoinTeam's `%s加入了队伍` team line precedes SendSpcToTeam.
    assert!(matches!(
        teammate_events.try_recv(),
        Ok(S2cMsg::Chat { text, .. }) if text.ends_with("加入了队伍")
    ));
    assert!(
        matches!(teammate_events.try_recv(), Ok(S2cMsg::NpcSpawned { npc })
        if npc.id == "entity/player/漫游者")
    );
    assert!(
        matches!(teammate_events.try_recv(), Ok(S2cMsg::ActorMotionPlan { plan })
        if plan.actor_id == "entity/player/漫游者")
    );
    assert!(teammate_events.try_recv().is_err());
}

#[tokio::test]
async fn repeated_random_move_while_running_keeps_the_live_route() {
    // Arrange: RandomMove reuses its remembered destination while DoRun is
    // already in NPC_RUN; it must not restart FindPath or the motion plan.
    let (world, mut player, mut visibility, intent) = fixture();
    player.location.x = 96;
    player.pending.pending_item_use = Some(pending_item_use());
    let mut peer_events = {
        let mut world = world.lease().await;
        world.online.insert(player.name.clone(), player.clone());
        world.maps[&player.location.map].observe()
    };
    let mut revision = 0;
    let mut map_rx = None;
    let mut port = SessionPort {
        account: "roam-parity",
        revision: &mut revision,
        player: &mut player,
        world: &world,
        storage_url: "invalid://no-storage",
        map_rx: &mut map_rx,
        visibility: &mut visibility,
        response: crate::session::Out::new(),
    };
    let original = world.lease().await.assistant_navigations[&port.player.name].clone();

    // Act
    roam(&mut port, &intent, 2_000).await.unwrap();
    port.player.location.x = 128;
    port.player.pending.pending_item_use = Some(pending_item_use());
    roam(&mut port, &intent, 3_000).await.unwrap();

    // Assert: neither rendered frame was sent as an accepted Pos, so the
    // source server keeps the route-start rollback origin at (32, 16).
    assert!(port.response.is_empty());
    assert_eq!(
        (
            port.player.motion.move_run_start_x,
            port.player.motion.move_run_start_y
        ),
        (32, 16)
    );
    assert!(port.player.pending.pending_item_use.is_none());
    let first = peer_events.try_recv().expect("first source Run packet");
    let second = peer_events.try_recv().expect("second source Run packet");
    assert!(peer_events.try_recv().is_err());
    assert!(matches!(first, S2cMsg::ActorRunReaffirmed { reaffirmed }
        if reaffirmed.movement_id == 55 && reaffirmed.reaffirm_seq == 1
            && (reaffirmed.position.x, reaffirmed.position.y) == (96, 16)
            && (reaffirmed.destination.x, reaffirmed.destination.y) == (288, 16)));
    assert!(matches!(second, S2cMsg::ActorRunReaffirmed { reaffirmed }
        if reaffirmed.movement_id == 55 && reaffirmed.reaffirm_seq == 2
            && (reaffirmed.position.x, reaffirmed.position.y) == (128, 16)
            && (reaffirmed.destination.x, reaffirmed.destination.y) == (288, 16)));
    let world = world.lease().await;
    let route = &world.assistant_navigations[&port.player.name];
    assert_eq!(world.next_assistant_movement_id, 55);
    assert_eq!(route.movement_id, original.movement_id);
    assert_eq!(route.waypoints, original.waypoints);
    assert_eq!(route.reaffirm_seq, 2);
    assert_eq!(route.pending_destination, None);
    assert_eq!(world.online[&port.player.name].motion.move_run_start_x, 32);
    assert!(world.online[&port.player.name]
        .pending
        .pending_item_use
        .is_none());
}

#[tokio::test]
async fn rooted_repeat_dorun_does_not_reject_the_existing_roam() {
    // Arrange: source DoRun returns before FindPath/SendSpcRun when FIXUP is
    // active. The ongoing OnRun route must not be rejected by that callback.
    let (world, mut player, mut visibility, intent) = fixture();
    player.effects.timers[crate::effects::TIMER_FIXUP] = 1;
    player.pending.pending_item_use = Some(pending_item_use());
    let mut peer_events = world.lease().await.maps[&player.location.map].observe();
    let original = world.lease().await.assistant_navigations[&player.name].clone();
    let mut revision = 0;
    let mut map_rx = None;
    let mut port = SessionPort {
        account: "roam-parity",
        revision: &mut revision,
        player: &mut player,
        world: &world,
        storage_url: "invalid://no-storage",
        map_rx: &mut map_rx,
        visibility: &mut visibility,
        response: crate::session::Out::new(),
    };

    // Act
    roam(&mut port, &intent, 2_000).await.unwrap();

    // Assert
    assert!(port.response.is_empty());
    assert!(port.player.pending.pending_item_use.is_some());
    assert!(peer_events.try_recv().is_err());
    let world = world.lease().await;
    let runtime = &world.assistant_runtimes[&port.player.name];
    let route = &world.assistant_navigations[&port.player.name];
    assert_eq!(runtime.pending_navigation_id, Some(8));
    assert_eq!(route.movement_id, original.movement_id);
    assert_eq!(route.waypoints, original.waypoints);
    assert_eq!(route.reaffirm_seq, 0);
}

#[tokio::test]
async fn rejected_reaffirm_cannot_take_over_a_retained_route() {
    // Arrange: the pose still says Run, but server movement has stopped.
    // A new RandomMove intent would otherwise transfer the old route's
    // navigation ownership and pending destination before packet rejection.
    let (world, mut player, mut visibility, _) = fixture();
    player.motion.move_running = false;
    player.pending.pending_item_use = Some(pending_item_use());
    let (intent, original, mut peer_events) = {
        let mut world = world.lease().await;
        let runtime = world.assistant_runtimes.get_mut(&player.name).unwrap();
        runtime.pending_navigation_id = Some(9);
        runtime.remember_roam_destination_for_test((416, 16));
        let intent = Intent::NavigateToRoam {
            run_id: runtime.run_id,
            revision: runtime.revision,
            navigation_id: 9,
            allow_auto_mount: false,
        };
        (
            intent,
            world.assistant_navigations[&player.name].clone(),
            world.maps[&player.location.map].observe(),
        )
    };
    let mut revision = 0;
    let mut map_rx = None;
    let mut port = SessionPort {
        account: "roam-parity",
        revision: &mut revision,
        player: &mut player,
        world: &world,
        storage_url: "invalid://no-storage",
        map_rx: &mut map_rx,
        visibility: &mut visibility,
        response: crate::session::Out::new(),
    };

    // Act
    roam(&mut port, &intent, 2_000).await.unwrap();

    // Assert
    assert!(port.response.is_empty());
    assert!(port.player.pending.pending_item_use.is_some());
    assert!(peer_events.try_recv().is_err());
    let world = world.lease().await;
    let route = &world.assistant_navigations[&port.player.name];
    assert_eq!(route.movement_id, original.movement_id);
    assert_eq!(route.navigation_id, original.navigation_id);
    assert_eq!(route.target_entity_id, original.target_entity_id);
    assert_eq!(route.pending_destination, original.pending_destination);
    assert_eq!(route.waypoints, original.waypoints);
    assert_eq!(route.reaffirm_seq, 0);
}

#[tokio::test]
async fn changed_random_destination_waits_for_the_next_waypoint() {
    // Arrange: a new remembered destination is visible to DoRun, but the
    // original path and browser plan are still active within this callback.
    let (world, mut player, mut visibility, intent) = fixture();
    world
        .lease()
        .await
        .assistant_runtimes
        .get_mut(&player.name)
        .unwrap()
        .remember_roam_destination_for_test((416, 16));
    let mut revision = 0;
    let mut map_rx = None;
    let mut port = SessionPort {
        account: "roam-parity",
        revision: &mut revision,
        player: &mut player,
        world: &world,
        storage_url: "invalid://no-storage",
        map_rx: &mut map_rx,
        visibility: &mut visibility,
        response: crate::session::Out::new(),
    };
    let original = world.lease().await.assistant_navigations[&port.player.name].clone();

    // Act
    roam(&mut port, &intent, 2_000).await.unwrap();

    // Assert
    assert!(port.response.is_empty());
    let world = world.lease().await;
    let route = &world.assistant_navigations[&port.player.name];
    assert_eq!(world.next_assistant_movement_id, 55);
    assert_eq!(route.movement_id, original.movement_id);
    assert_eq!(route.waypoints, original.waypoints);
    assert_eq!(route.pending_destination, Some((416, 16)));
}

#[tokio::test]
async fn sampled_random_destination_reaffirms_after_a_manual_ground_run() {
    // Arrange: this Assistant sampled (288, 16) before the player clicked a
    // different ground point. Source DoRun retains the old waypoints and the
    // next natural RandomMove callback uses the remembered sample, not a new
    // random coordinate or the latest manual click.
    let (world, mut player, mut visibility, intent) = fixture();
    let (original, mut peer_events, run_id, revision) = {
        let mut world = world.lease().await;
        let original = world.assistant_navigations[&player.name].clone();
        let peer_events = world.maps[&player.location.map].observe();
        let runtime = &world.assistant_runtimes[&player.name];
        let (run_id, revision) = (runtime.run_id, runtime.revision);
        super::super::defer_client_run(&player, &mut world, (416, 16));
        assert_eq!(
            world.assistant_navigations[&player.name].pending_destination,
            Some((416, 16))
        );
        (original, peer_events, run_id, revision)
    };
    let mut account_revision = 0;
    let mut map_rx = None;
    let mut port = SessionPort {
        account: "manual-ground-roam-parity",
        revision: &mut account_revision,
        player: &mut player,
        world: &world,
        storage_url: "invalid://no-storage",
        map_rx: &mut map_rx,
        visibility: &mut visibility,
        response: crate::session::Out::new(),
    };

    // Act: one already-admitted source MainLoop callback invokes RandomMove.
    roam(&mut port, &intent, 2_000).await.unwrap();

    // Assert: no new path or movement identity; the previous sample wins.
    assert!(port.response.is_empty());
    let reaffirmed = peer_events.try_recv().expect("natural callback reaffirm");
    assert!(
        matches!(reaffirmed, S2cMsg::ActorRunReaffirmed { reaffirmed }
        if reaffirmed.movement_id == original.movement_id
            && (reaffirmed.destination.x, reaffirmed.destination.y) == (288, 16)
            && reaffirmed.run_id == run_id
            && reaffirmed.assistant_runtime_revision == revision)
    );
    let world = world.lease().await;
    let route = &world.assistant_navigations[&port.player.name];
    assert_eq!(route.movement_id, original.movement_id);
    assert_eq!(route.waypoints, original.waypoints);
    assert_eq!(route.pending_destination, None);
    let runtime = &world.assistant_runtimes[&port.player.name];
    assert_eq!((runtime.run_id, runtime.revision), (run_id, revision));
    assert_ne!(runtime.phase, Phase::Idle);
}

#[test]
fn on_run_replans_the_deferred_roam_at_a_waypoint_with_live_occupancy() {
    // Arrange: the remembered destination changed while Run was active, and
    // a visible NPC stood on the route before OnRun reached its next point.
    let (world, mut player, visibility, _) = fixture();
    let mut world = world.try_lease().unwrap();
    let mut route = world.assistant_navigations.remove(&player.name).unwrap();
    route.pending_destination = Some((416, 16));
    (player.location.x, player.location.y) = (96, 16);
    world.maps.get_mut("漫游走廊").unwrap().npcs[0].state = EntityState::Stand;

    // Act
    let outcome =
        assistant::advance_navigation_visible(&mut route, &mut player, &world, &visibility, 1_040);

    // Assert
    assert_eq!(outcome, NavigationAdvance::Progress);
    assert_eq!(route.route_destination, (416, 16));
    assert_eq!(route.fixed_destination, Some((160, 16)));
    assert_eq!(route.waypoints, vec![(160, 16)]);
    let [stop, plan] =
        assistant::motion_replanned(&mut route, &player, 56).expect("waypoint replan projection");
    assert!(matches!(stop, S2cMsg::ActorMotionStopped { .. }));
    assert!(matches!(plan, S2cMsg::ActorMotionPlan { plan }
        if plan.movement_id == 56
            && plan.requested_destination.map(|point| (point.x, point.y)) == Some((416, 16))
            && plan.waypoints.last().map(|point| (point.x, point.y)) == Some((160, 16))));
}

#[tokio::test]
async fn fresh_roam_id_adopts_a_running_chase_without_new_pathfinding() {
    // Arrange: the NPC still exists in the map, but a new observation has
    // dropped it; the reducer now owns a fresh roam ID while Run continues.
    let (world, mut player, mut visibility, intent) = fixture();
    let (original_id, original_waypoints) = {
        let mut world = world.lease().await;
        let target_id = world.maps["漫游走廊"].npcs[0].id.clone();
        let chase_intent = Intent::NavigateToEntity {
            run_id: 1,
            revision: 1,
            navigation_id: 7,
            activity: ActivityKind::Combat,
            target_entity_id: target_id,
            desired_range_x: 0,
            desired_range_y: 0,
            desired_distance: None,
        };
        let (route, _) = assistant::plan_navigation(&player, &world, &chase_intent, 55, 1_000)
            .expect("live chase route");
        let original_waypoints = route.waypoints.clone();
        let original_id = route.movement_id;
        world
            .assistant_navigations
            .insert(player.name.clone(), route);
        (original_id, original_waypoints)
    };
    let mut revision = 0;
    let mut map_rx = None;
    let mut port = SessionPort {
        account: "roam-parity",
        revision: &mut revision,
        player: &mut player,
        world: &world,
        storage_url: "invalid://no-storage",
        map_rx: &mut map_rx,
        visibility: &mut visibility,
        response: crate::session::Out::new(),
    };

    // Act
    roam(&mut port, &intent, 2_000).await.unwrap();

    // Assert
    assert!(port.response.is_empty());
    let world = world.lease().await;
    let route = &world.assistant_navigations[&port.player.name];
    assert_eq!(world.next_assistant_movement_id, 55);
    assert_eq!(route.navigation_id, 8);
    assert_eq!(route.movement_id, original_id);
    assert_eq!(route.waypoints, original_waypoints);
    assert!(route.target_entity_id.is_empty());
    assert_eq!(route.fixed_destination, original_waypoints.last().copied());
    assert_eq!(route.pending_destination, Some((288, 16)));
}

#[test]
fn final_waypoint_stands_before_consuming_deferred_destination() {
    // Arrange: source OnRun ends the current path at its final waypoint
    // before the deferred m_Dest can trigger a fresh FindPath.
    let (world, mut player, visibility, _) = fixture();
    let mut world = world.try_lease().unwrap();
    let mut route = world.assistant_navigations.remove(&player.name).unwrap();
    let old_end = route.fixed_destination.unwrap();
    (player.location.x, player.location.y) = old_end;
    route.waypoint_index = route.waypoints.len() - 1;
    route.pending_destination = Some((416, 16));

    // Act
    let outcome =
        assistant::advance_navigation_visible(&mut route, &mut player, &world, &visibility, 1_040);

    // Assert
    assert_eq!(outcome, NavigationAdvance::RouteFinished);
    assert_eq!(route.pending_destination, Some((416, 16)));
    assert_eq!(route.fixed_destination, Some(old_end));
    assert!(route.presentation_replan.is_none());
}

#[test]
fn deferred_replan_refreshes_arrival_target_within_a_multi_frame_batch() {
    // Arrange: the old endpoint lies on the new route. A cached old target
    // would falsely report Reached before the new destination is approached.
    let (world, mut player, visibility, _) = fixture();
    let mut world = world.try_lease().unwrap();
    let mut route = world.assistant_navigations.remove(&player.name).unwrap();
    route.waypoints.truncate(2);
    route.fixed_destination = Some((160, 16));
    route.route_destination = (160, 16);
    route.pending_destination = Some((288, 16));
    (player.location.x, player.location.y) = (96, 16);

    // Act
    let outcome =
        assistant::advance_navigation_visible(&mut route, &mut player, &world, &visibility, 1_800);

    // Assert
    assert_eq!(outcome, NavigationAdvance::Progress);
    assert_eq!(route.fixed_destination, Some((288, 16)));
    assert!(
        player.location.x > 160,
        "the old endpoint must not end the new run"
    );
}
