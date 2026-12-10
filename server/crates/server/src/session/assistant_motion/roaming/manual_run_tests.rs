use super::roam;
use crate::{
    assistant::{Config, Intent, Phase, Runtime},
    session::assistant_cast::SessionPort,
    world::{SessionVisibility, World},
};
use std::collections::HashMap;
use xlqy3_shared::models::{
    EntityState, ItemContainer, ItemSlot, PendingItemUse, PlayerState, S2cMsg,
};

#[tokio::test]
async fn random_move_during_a_manual_run_accepts_dorun_without_inventing_a_path() {
    // Arrange: the player started Run manually, then the assistant sampled a
    // known random destination. The server has no assistant-owned waypoints.
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.spawn_map("手动路径", &[]);
    let mut player = PlayerState {
        name: "先手动移动".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "手动路径".into(),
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
            move_run_start_y: 8,
            ..Default::default()
        },
        pending: xlqy3_shared::models::PendingActions {
            pending_item_use: Some(PendingItemUse {
                container: ItemContainer::Bag,
                slot: 3,
                expected_item: ItemSlot {
                    name: "土地符".into(),
                    quantity: 1,
                    ..ItemSlot::default()
                },
                script_file: "\\task\\物品\\土地符.txt".into(),
                ticks_remaining: 2,
            }),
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
    runtime.remember_roam_destination_for_test((300, 405));
    let intent = Intent::NavigateToRoam {
        run_id: runtime.run_id,
        revision: runtime.revision,
        navigation_id: 8,
        allow_auto_mount: false,
    };
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    world.online.insert(player.name.clone(), player.clone());
    let mut peer_events = world.maps[&player.location.map].observe();
    let world = crate::world::share(world);
    let mut visibility = SessionVisibility::new(
        &player.name,
        &player.location.map,
        player.location.x,
        player.location.y,
        &[],
    );
    let mut revision = 0;
    let mut map_rx = None;
    let mut port = SessionPort {
        account: "manual-run-parity",
        revision: &mut revision,
        player: &mut player,
        world: &world,
        storage_url: "invalid://no-storage",
        map_rx: &mut map_rx,
        visibility: &mut visibility,
        response: crate::session::Out::new(),
    };

    // Act: C++ RandomMove calls DoRun even though the Run was manual.
    roam(&mut port, &intent, 2_000).await.unwrap();

    // Assert: RecvSpcRun side effects occur, but no unknown manual path is
    // reconstructed as a new assistant motion plan.
    assert_eq!(port.player.actor.entity_state, EntityState::Run);
    assert!(port.player.motion.move_running);
    assert_eq!((port.player.location.x, port.player.location.y), (96, 16));
    assert_eq!(
        (
            port.player.motion.move_run_start_x,
            port.player.motion.move_run_start_y
        ),
        (96, 16)
    );
    assert!(port.player.pending.pending_item_use.is_none());
    let world = world.lease().await;
    assert!(!world.assistant_navigations.contains_key(&port.player.name));
    assert_eq!(world.online[&port.player.name].motion.move_run_start_x, 96);
    assert_eq!(world.online[&port.player.name].motion.move_run_start_y, 16);
    assert!(world.online[&port.player.name]
        .pending
        .pending_item_use
        .is_none());
    // The owner is excluded from map/team broadcasts. Its local source path
    // still needs this callback's raw DoRun to defer a turn at a waypoint.
    assert!(!port.response.is_empty(), "owner missed sampled DoRun");
    let owner_event = crate::session::outgoing::game_messages(&port.response).remove(0);
    assert!(matches!(owner_event, S2cMsg::PlayerRun {
        id, x: 96, y: 16, dest_x: 300, dest_y: 405, speed: 2,
    } if id == "entity/player/先手动移动"));
    // The source repeats the raw DoRun packet. A peer keeps its existing
    // local path; the server must not fabricate the unknown waypoints/ID.
    let events: Vec<_> = std::iter::from_fn(|| peer_events.try_recv().ok()).collect();
    assert!(events
        .iter()
        .any(|event| matches!(event, S2cMsg::PlayerRun {
        id, x: 96, y: 16, dest_x: 300, dest_y: 405, speed: 2,
    } if id == "entity/player/先手动移动")));
    assert!(!events
        .iter()
        .any(|event| matches!(event, S2cMsg::ActorMotionPlan { .. })));
}

#[test]
fn manual_run_without_a_sampled_random_destination_does_not_invent_dorun() {
    // Arrange: Web represents the original client's uninitialized m_RandomX/Y
    // with a (0, 0) sentinel. That is not a known destination packet.
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    let mut player = PlayerState {
        name: "尚未抽样".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "手动路径".into(),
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
            move_run_start_y: 8,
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
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    world.online.insert(player.name.clone(), player.clone());

    // Act: no prior RandomMove sampling supplied a destination.
    let accepted = super::super::reaffirm::unowned_run(&mut player, &mut world, 1, 1, 8);

    // Assert: no authoritative Run side effects claim an undefined packet.
    assert!(accepted.is_none());
    assert_eq!(
        (
            player.motion.move_run_start_x,
            player.motion.move_run_start_y
        ),
        (32, 8)
    );
    assert_eq!(world.online[&player.name].motion.move_run_start_x, 32);
    assert_eq!(world.online[&player.name].motion.move_run_start_y, 8);
    assert!(!world.assistant_navigations.contains_key(&player.name));
}
