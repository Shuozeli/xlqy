use super::reaffirm::existing_run;
use crate::{
    assistant::{
        advance_navigation, plan_roam_navigation, Config, Intent, NavigationAdvance, Runtime,
    },
    effects::{tick_player_effects, TIMER_SPEED, TIMER_SPEED_TIME},
    world::World,
};
use std::collections::HashMap;
use tokio::sync::mpsc;
use xlqy3_shared::models::{EntityState, PlayerState, S2cMsg};

#[test]
fn assistant_random_roam_uses_expired_speed_on_the_next_waypoint_frame_without_restarting() {
    // Arrange: RandomMove has remembered a destination while NPC_RUN is
    // active. The source's one-second speed effect expires just after the
    // first waypoint is reached, so the following OnRun frame must use the
    // base speed and continue beyond that waypoint in the same frame.
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map("测试", 7, 1, vec![0; 7]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    world.spawn_map("测试", &[]);
    let mut player = PlayerState {
        name: "游走者".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "测试".into(),
            x: 32,
            y: 16,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            speed: 4,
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
            ..Default::default()
        },
        ..Default::default()
    };
    player.effects.timers[TIMER_SPEED] = 8;
    player.effects.timers[TIMER_SPEED_TIME] = 1;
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
    runtime.remember_roam_destination_for_test((416, 16));
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    let intent = Intent::NavigateToRoam {
        run_id: 1,
        revision: 1,
        navigation_id: 8,
        allow_auto_mount: true,
    };
    let (mut route, initial) =
        plan_roam_navigation(&player, &mut world, &intent, 55, 840).expect("source roam path");
    assert_eq!(route.waypoints.first(), Some(&(96, 16)));
    assert_eq!(route.speed, 8);
    assert!(matches!(initial, S2cMsg::ActorMotionPlan { .. }));
    for now_ms in [880, 920, 960, 1_000] {
        assert_eq!(
            advance_navigation(&mut route, &mut player, &world, now_ms),
            NavigationAdvance::Progress
        );
    }
    assert_eq!((player.location.x, player.location.y), (96, 16));
    assert_eq!(route.waypoint_index, 0);
    let original_waypoints = route.waypoints.clone();
    world
        .assistant_navigations
        .insert(player.name.clone(), route);
    world.online.insert(player.name.clone(), player.clone());
    let (owner_sender, mut owner_receiver) = mpsc::unbounded_channel();
    world
        .mailboxes
        .messages
        .attach(player.name.clone(), owner_sender);
    let mut peer_events = world.maps[&player.location.map].observe();

    // Act: the timer expires, RandomMove reaffirms the same raw destination,
    // and the next 40 ms OnRun frame consumes the attained node.
    tick_player_effects(&mut player, &world.data.skills, 1);
    let accepted = existing_run(&mut player, &mut world, 1, 1, 8, (416, 16), 1_000);
    let mut route = world
        .assistant_navigations
        .remove(&player.name)
        .expect("retained assistant route");
    let next_frame = advance_navigation(&mut route, &mut player, &world, 1_040);

    // Assert: both observers receive the live base speed, while the old
    // movement and sampled RandomMove path continue without an idle frame.
    assert!(accepted);
    assert_eq!(player.effects.timers[TIMER_SPEED], 0);
    assert_eq!(player.effects.timers[TIMER_SPEED_TIME], 0);
    let owner = owner_receiver.try_recv().expect("owner speed boundary");
    let peer = peer_events.try_recv().expect("peer speed boundary");
    assert!(matches!((&owner, &peer),
        (S2cMsg::ActorRunReaffirmed { reaffirmed: owner_event },
         S2cMsg::ActorRunReaffirmed { reaffirmed: peer_event })
        if owner_event == peer_event
            && owner_event.movement_id == 55
            && owner_event.run_id == 1
            && owner_event.assistant_runtime_revision == 1
            && owner_event.reaffirm_seq == 1
            && owner_event.speed == 4
            && (owner_event.position.x, owner_event.position.y) == (96, 16)
            && (owner_event.destination.x, owner_event.destination.y) == (416, 16)));
    assert!(owner_receiver.try_recv().is_err());
    assert!(peer_events.try_recv().is_err());
    assert_eq!(next_frame, NavigationAdvance::Progress);
    assert_eq!((player.location.x, player.location.y), (104, 16));
    assert_eq!(route.speed, 4);
    assert_eq!(route.waypoint_index, 1);
    assert_eq!(route.waypoints, original_waypoints);
    assert_eq!(route.movement_id, 55);
    assert_eq!(
        (route.run_id, route.runtime_revision, route.navigation_id),
        (1, 1, 8)
    );
    assert!(route.presentation_replan.is_none());
}
