use super::reaffirm::{existing_run, publish_legacy_player_run};
use crate::{
    assistant::NavigationExecution,
    world::{player_view, SessionVisibility, World},
};
use std::collections::HashMap;
use tokio::sync::mpsc;
use xlqy3_shared::models::{EntityState, PlayerState, S2cMsg};

fn world_with_run() -> (World, PlayerState) {
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.spawn_map("走廊", &[]);
    let player = PlayerState {
        name: "队长".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "走廊".into(),
            x: 96,
            y: 16,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            speed: 2,
            life_max: 100,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 100,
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
    world.online.insert(player.name.clone(), player.clone());
    world.assistant_navigations.insert(
        player.name.clone(),
        NavigationExecution {
            movement_id: 9,
            reaffirm_seq: 0,
            navigation_id: 2,
            run_id: 7,
            runtime_revision: 3,
            map_id: player.location.map.clone(),
            target_entity_id: String::new(),
            route_destination: (320, 16),
            pending_destination: None,
            fixed_destination: Some((320, 16)),
            desired_range_x: 0,
            desired_range_y: 0,
            desired_distance: None,
            waypoints: vec![(160, 16), (320, 16)],
            waypoint_index: 0,
            last_accepted_checkpoint: (player.location.x, player.location.y),
            last_advanced_at_ms: 1_000,
            speed: 2,
            presentation_replan: None,
        },
    );
    (world, player)
}

#[test]
fn accepted_reaffirm_reaches_near_peers_and_all_same_map_teammates_only() {
    // Arrange: the source server broadcasts in the near rectangle and then
    // independently relays to same-map team members, even outside that window.
    let (mut world, mut actor) = world_with_run();
    world.parties.create(&actor).unwrap();
    let mut receivers = Vec::new();
    for (name, map, is_teammate) in [
        ("近队友", "走廊", true),
        ("远队友", "走廊", true),
        ("异图队友", "别图", true),
        ("近非队友", "走廊", false),
    ] {
        let peer = PlayerState {
            name: name.into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: map.into(),
                x: if name == "远队友" { 5_000 } else { 128 },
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
        if is_teammate {
            world.parties.accept_invite(&actor.name, &peer).unwrap();
        }
        world.online.insert(name.into(), peer);
        let (sender, receiver) = mpsc::unbounded_channel();
        world.mailboxes.messages.attach(name.into(), sender);
        receivers.push((name, receiver));
    }
    let mut map_events = world.maps[&actor.location.map].observe();
    let actor_view = player_view(&actor, &world.data);
    let mut near_visibility =
        SessionVisibility::new("近非队友", &actor.location.map, 128, 16, &[actor_view]);
    let mut far_visibility = SessionVisibility::new("远队友", &actor.location.map, 5_000, 16, &[]);
    let original_waypoints = world.assistant_navigations[&actor.name].waypoints.clone();

    // Act
    let accepted = existing_run(&mut actor, &mut world, 7, 3, 2, (416, 16), 2_000);

    // Assert
    assert!(accepted);
    let broadcast = map_events.try_recv().expect("near-map broadcast");
    assert!(
        matches!(broadcast, S2cMsg::ActorRunReaffirmed { ref reaffirmed }
        if reaffirmed.reaffirm_seq == 1 && reaffirmed.movement_id == 9
            && (reaffirmed.destination.x, reaffirmed.destination.y) == (416, 16))
    );
    assert!(matches!(
        near_visibility.filter_map_event(broadcast.clone(), &actor.location.map, 128, 16),
        Some(S2cMsg::ActorRunReaffirmed { .. })
    ));
    assert!(far_visibility
        .filter_map_event(broadcast, &actor.location.map, 5_000, 16)
        .is_none());
    assert!(map_events.try_recv().is_err());
    for (name, mut receiver) in receivers {
        if name == "近队友" || name == "远队友" {
            assert!(
                matches!(receiver.try_recv(), Ok(S2cMsg::ActorRunReaffirmed { .. })),
                "{name}"
            );
        } else {
            assert!(receiver.try_recv().is_err(), "{name}");
        }
    }
    let route = &world.assistant_navigations[&actor.name];
    assert_eq!(route.movement_id, 9);
    assert_eq!(route.waypoints, original_waypoints);
    assert_eq!(
        (actor.motion.move_run_start_x, actor.motion.move_run_start_y),
        (96, 16)
    );
}

#[test]
fn source_reaffirm_uses_last_accepted_waypoint_as_rollback_origin() {
    // Arrange: the source client has moved eight units into the next 40 ms
    // segment, but its server has only accepted the route-start position.
    let (mut world, mut actor) = world_with_run();
    actor.location.x = 104;
    actor.motion.move_checkpoints = 1;
    world.online.insert(actor.name.clone(), actor.clone());
    let mut events = world.maps[&actor.location.map].observe();

    // Act: repeated Assistant DoRun sends the client's current coordinate,
    // while RecvSpcRun records the server's last accepted Pos for rollback.
    let accepted = existing_run(&mut actor, &mut world, 7, 3, 2, (416, 16), 2_000);

    // Assert: a reaffirm does not reset the same-second speed budget.
    assert!(accepted);
    assert_eq!(
        (actor.motion.move_run_start_x, actor.motion.move_run_start_y),
        (96, 16)
    );
    assert_eq!(actor.motion.move_checkpoints, 1);
    assert_eq!(world.online[&actor.name].motion.move_run_start_x, 96);
    assert!(
        matches!(events.try_recv(), Ok(S2cMsg::ActorRunReaffirmed { reaffirmed })
        if (reaffirmed.position.x, reaffirmed.position.y) == (104, 16))
    );
}

#[test]
fn source_reaffirm_advances_rollback_origin_only_after_an_accepted_waypoint() {
    // Arrange: a completed waypoint was accepted at x=160, then the Web
    // presentation advanced eight pixels into the next source frame.
    let (mut world, mut actor) = world_with_run();
    let route = world.assistant_navigations.get_mut(&actor.name).unwrap();
    route.last_accepted_checkpoint = (160, 16);
    route.waypoint_index = 1;
    actor.location.x = 168;
    actor.motion.move_checkpoints = 2;

    // Act
    let accepted = existing_run(&mut actor, &mut world, 7, 3, 2, (416, 16), 2_000);

    // Assert: DoRun refreshes rollback origin without resetting speed credit.
    assert!(accepted);
    assert_eq!(
        (actor.motion.move_run_start_x, actor.motion.move_run_start_y),
        (160, 16)
    );
    assert_eq!(actor.motion.move_checkpoints, 2);
    assert_eq!(world.online[&actor.name].motion.move_run_start_x, 160);
}

#[test]
fn stale_navigation_cannot_reaffirm_or_refresh_rollback_origin() {
    // Arrange
    let (mut world, mut actor) = world_with_run();
    let mut events = world.maps[&actor.location.map].observe();

    // Act
    let accepted = existing_run(&mut actor, &mut world, 7, 3, 999, (416, 16), 2_000);

    // Assert
    assert!(!accepted);
    assert_eq!(
        (actor.motion.move_run_start_x, actor.motion.move_run_start_y),
        (32, 16)
    );
    assert_eq!(world.assistant_navigations[&actor.name].reaffirm_seq, 0);
    assert!(events.try_recv().is_err());
}

#[test]
fn accepted_reaffirm_reports_live_speed_and_retains_the_route() {
    // Arrange: the player gained speed while the assistant still owns Run.
    let (mut world, mut actor) = world_with_run();
    actor.derived.speed = 4;
    let before = world.assistant_navigations[&actor.name].clone();
    let mut events = world.maps[&actor.location.map].observe();

    // Act
    let accepted = existing_run(&mut actor, &mut world, 7, 3, 2, (416, 16), 2_000);

    // Assert: the repeated source packet carries the live authoritative speed
    // while the path and movement identity remain retained.
    assert!(accepted);
    assert!(
        matches!(events.try_recv(), Ok(S2cMsg::ActorRunReaffirmed { reaffirmed })
        if reaffirmed.speed == 4 && reaffirmed.movement_id == before.movement_id
            && reaffirmed.reaffirm_seq == 1)
    );
    let route = &world.assistant_navigations[&actor.name];
    assert_eq!(route.movement_id, before.movement_id);
    assert_eq!(route.waypoint_index, before.waypoint_index);
    assert_eq!(route.waypoints, before.waypoints);
}

#[test]
fn accepted_speed_reaffirm_directly_reaches_owner_once_without_a_second_peer_packet() {
    // Arrange: source RecvSpcRun's map broadcast excludes its own actor, but
    // the Web owner's retained typed track still needs this speed boundary.
    let (mut world, mut actor) = world_with_run();
    actor.derived.speed = 4;
    let (owner_sender, mut owner_receiver) = mpsc::unbounded_channel();
    world
        .mailboxes
        .messages
        .attach(actor.name.clone(), owner_sender);
    let mut map_events = world.maps[&actor.location.map].observe();
    let actor_view = player_view(&actor, &world.data);
    let mut peer_visibility =
        SessionVisibility::new("旁观者", &actor.location.map, 128, 16, &[actor_view]);
    let mut owner_visibility = SessionVisibility::new(
        &actor.name,
        &actor.location.map,
        actor.location.x,
        actor.location.y,
        &[],
    );

    // Act: one accepted in-progress source Run changes the live speed from 2
    // to 4 without creating a new path or movement identity.
    let accepted = existing_run(&mut actor, &mut world, 7, 3, 2, (416, 16), 2_000);

    // Assert: direct owner and map peer see the same authoritative event, and
    // the owner cannot also receive the map echo.
    assert!(accepted);
    let owner = owner_receiver
        .try_recv()
        .expect("owner typed speed boundary");
    let broadcast = map_events.try_recv().expect("peer map broadcast");
    assert!(matches!((&owner, &broadcast),
        (S2cMsg::ActorRunReaffirmed { reaffirmed: owner_event },
         S2cMsg::ActorRunReaffirmed { reaffirmed: peer_event })
        if owner_event == peer_event
            && owner_event.movement_id == 9
            && owner_event.reaffirm_seq == 1
            && owner_event.run_id == 7
            && owner_event.assistant_runtime_revision == 3
            && owner_event.speed == 4
            && (owner_event.position.x, owner_event.position.y) == (96, 16)
            && (owner_event.destination.x, owner_event.destination.y) == (416, 16)));
    assert!(matches!(
        peer_visibility.filter_map_event(broadcast.clone(), &actor.location.map, 128, 16),
        Some(S2cMsg::ActorRunReaffirmed { .. })
    ));
    assert!(owner_visibility
        .filter_map_event(
            broadcast,
            &actor.location.map,
            actor.location.x,
            actor.location.y
        )
        .is_none());
    assert!(owner_receiver.try_recv().is_err());
    assert!(map_events.try_recv().is_err());
    assert_eq!(world.assistant_navigations[&actor.name].movement_id, 9);
}

#[test]
fn accepted_manual_run_relays_raw_destination_to_near_map_and_same_map_party() {
    // Arrange
    let (mut world, actor) = world_with_run();
    world.parties.create(&actor).unwrap();
    let mut receivers = Vec::new();
    for (name, map, x) in [
        ("近队友", "走廊", 128),
        ("远队友", "走廊", 5_000),
        ("异图队友", "别图", 128),
    ] {
        let peer = PlayerState {
            name: name.into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: map.into(),
                x: x,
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
        world.parties.accept_invite(&actor.name, &peer).unwrap();
        world.online.insert(name.into(), peer);
        let (sender, receiver) = mpsc::unbounded_channel();
        world.mailboxes.messages.attach(name.into(), sender);
        receivers.push((name, receiver));
    }
    let mut events = world.maps[&actor.location.map].observe();
    let actor_view = player_view(&actor, &world.data);
    let mut near = SessionVisibility::new("近队友", &actor.location.map, 128, 16, &[actor_view]);
    let mut far = SessionVisibility::new("远队友", &actor.location.map, 5_000, 16, &[]);

    // Act: no route or movement ID is minted for this legacy source packet.
    publish_legacy_player_run(
        &world,
        &actor,
        (actor.location.x, actor.location.y),
        (416, 32),
    );

    // Assert
    let broadcast = events.try_recv().unwrap();
    assert!(matches!(broadcast, S2cMsg::PlayerRun {
        ref id, x: 96, y: 16, dest_x: 416, dest_y: 32, speed: 2,
    } if id == "entity/player/队长"));
    assert!(matches!(
        near.filter_map_event(broadcast.clone(), &actor.location.map, 128, 16),
        Some(S2cMsg::PlayerRun { .. })
    ));
    assert!(far
        .filter_map_event(broadcast, &actor.location.map, 5_000, 16)
        .is_none());
    assert!(events.try_recv().is_err());
    for (name, mut receiver) in receivers {
        if name == "异图队友" {
            assert!(receiver.try_recv().is_err());
        } else {
            assert!(
                matches!(receiver.try_recv(), Ok(S2cMsg::PlayerRun { .. })),
                "{name}"
            );
        }
    }
}
