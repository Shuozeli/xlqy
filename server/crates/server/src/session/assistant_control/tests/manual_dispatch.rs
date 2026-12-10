use super::fixture::Fixture;
use crate::assistant::{self, Intent, Phase};
use std::time::Duration;
use xlqy3_shared::models::*;

const START_MS: u64 = 1_000_000;
const SOURCE_DESTINATION: (u16, u16) = (1_800, 1_000);
const MANUAL_DESTINATION: (u16, u16) = (1_500, 900);
const MOVEMENT_ID: u64 = 55;

async fn session_tick(fixture: &mut Fixture, elapsed: Duration) -> Vec<S2cMsg> {
    fixture
        .world
        .lease()
        .await
        .simulation_clock
        .advance(elapsed)
        .unwrap();
    let mut visibility = crate::world::SessionVisibility::new(
        &fixture.player.name,
        &fixture.player.location.map,
        fixture.player.location.x,
        fixture.player.location.y,
        &[],
    );
    let mut bytes = crate::session::Out::new();
    crate::session::world_job::publish(&fixture.world, &fixture.player).await;
    crate::session::handle_assistant_tick(
        "control-test",
        &mut fixture.revision,
        &mut fixture.player,
        &fixture.world,
        "invalid://native-world-without-storage",
        &mut bytes,
        &mut None,
        &mut visibility,
    )
    .await
    .unwrap();
    let messages = crate::session::outgoing::game_messages(&bytes);
    messages
}

async fn active_roam_session() -> Fixture {
    let mut fixture = Fixture::new(true).await;
    fixture.player.actor.entity_state = EntityState::Run;
    fixture.player.motion.move_running = true;
    {
        let mut world = fixture.world.lease().await;
        world
            .online
            .insert(fixture.player.name.clone(), fixture.player.clone());
        let mut runtime = world
            .assistant_runtimes
            .remove(&fixture.player.name)
            .unwrap();
        runtime.remember_roam_destination_for_test(SOURCE_DESTINATION);
        let observation = assistant::observe_world(&fixture.player, &world);
        let mut intents = runtime.tick(
            START_MS,
            &observation.player,
            &observation.targets,
            &observation.skills,
        );
        assert_eq!(intents.len(), 1);
        let intent = intents.pop().unwrap();
        assert!(matches!(intent, Intent::NavigateToRoam { .. }));
        world
            .assistant_runtimes
            .insert(fixture.player.name.clone(), runtime);
        let (route, _) = assistant::plan_roam_navigation(
            &fixture.player,
            &mut world,
            &intent,
            MOVEMENT_ID,
            START_MS,
        )
        .unwrap();
        assert_eq!(route.route_destination, SOURCE_DESTINATION);
        world
            .assistant_navigations
            .insert(fixture.player.name.clone(), route);
        world.next_assistant_movement_id = MOVEMENT_ID;
    }
    // The first connection tick establishes the source MainLoop epoch; it
    // cannot itself count as the post-command one-second callback.
    session_tick(&mut fixture, Duration::ZERO).await;
    fixture
}

fn no_manual_stop(messages: &[S2cMsg]) {
    assert!(!messages.iter().any(|message| matches!(
        message,
        S2cMsg::AssistantStateChanged {
            reason: AssistantRuntimeStopReason::ManualOverride,
            ..
        }
    )));
}

async fn assert_next_source_callback_continues(
    fixture: &mut Fixture,
    run_id: u64,
    revision: u64,
) -> u64 {
    // The 999 ms frame is not an admitted MainLoop callback. This prevents a
    // command result or a manually invoked decision from masquerading as one.
    let early = session_tick(fixture, Duration::from_millis(999)).await;
    no_manual_stop(&early);
    assert_eq!(
        fixture.world.lease().await.assistant_runtimes[&fixture.player.name]
            .statistics
            .running_ms,
        0
    );

    let callback = session_tick(fixture, Duration::from_millis(1)).await;
    no_manual_stop(&callback);
    let world = fixture.world.lease().await;
    let runtime = &world.assistant_runtimes[&fixture.player.name];
    assert_eq!((runtime.run_id, runtime.revision), (run_id, revision));
    assert_ne!(runtime.phase, Phase::Idle);
    assert_eq!(runtime.statistics.running_ms, 1_000);
    // OnRun may reach the deferred waypoint during the 999 ms presentation
    // window and issue a new typed plan. That does not allocate a new
    // Assistant run or revision.
    let movement_id = world.assistant_navigations[&fixture.player.name].movement_id;
    assert!(movement_id >= MOVEMENT_ID);
    movement_id
}

#[tokio::test]
async fn accepted_manual_run_retains_assistant_and_reaffirms_on_natural_callback() {
    // Arrange: Assistant.cpp::RandomMove has sampled a destination, and a
    // player ground click arrives during its physical Run (GameMain.cpp).
    let mut fixture = active_roam_session().await;
    let (run_id, revision) = {
        let world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        (runtime.run_id, runtime.revision)
    };
    let mut map_events = fixture.world.lease().await.maps[&fixture.player.location.map].observe();

    // Act: dispatch the real C2s Run through the authenticated session.
    let response = fixture
        .send(C2sMsg::Run {
            x: fixture.player.location.x,
            y: fixture.player.location.y,
            dest_x: MANUAL_DESTINATION.0,
            dest_y: MANUAL_DESTINATION.1,
            speed: crate::movement::authoritative_speed(&fixture.player),
        })
        .await;

    // Assert: the manual click changes the pending destination, not the
    // Assistant identity or the already-issued waypoints.
    no_manual_stop(&response);
    assert_eq!(fixture.player.actor.entity_state, EntityState::Run);
    {
        let world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        assert_eq!((runtime.run_id, runtime.revision), (run_id, revision));
        assert_eq!(
            world.assistant_navigations[&fixture.player.name].pending_destination,
            Some(MANUAL_DESTINATION)
        );
    }
    let movement_id = assert_next_source_callback_continues(&mut fixture, run_id, revision).await;
    assert!(
        std::iter::from_fn(|| map_events.try_recv().ok()).any(|event| matches!(
            event,
            S2cMsg::ActorRunReaffirmed { reaffirmed }
                if reaffirmed.movement_id == movement_id
                    && reaffirmed.run_id == run_id
                    && reaffirmed.assistant_runtime_revision == revision
                    && (reaffirmed.destination.x, reaffirmed.destination.y) == SOURCE_DESTINATION
        ))
    );
}

#[tokio::test]
async fn rejected_manual_run_retains_assistant_and_next_natural_callback() {
    // Arrange: a malformed speed cannot become a physical Run command.
    let mut fixture = active_roam_session().await;
    let (run_id, revision) = {
        let world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        (runtime.run_id, runtime.revision)
    };
    let mut map_events = fixture.world.lease().await.maps[&fixture.player.location.map].observe();

    // Act: dispatch a speed-mismatched ground click through the same session.
    let response = fixture
        .send(C2sMsg::Run {
            x: fixture.player.location.x,
            y: fixture.player.location.y,
            dest_x: MANUAL_DESTINATION.0,
            dest_y: MANUAL_DESTINATION.1,
            speed: 1,
        })
        .await;

    // Assert: source RecvSpcRun answers a wrong speed with the speed
    // correction (StateUpdate) and leaves the Assistant and its route alone.
    assert!(response
        .iter()
        .any(|message| matches!(message, S2cMsg::StateUpdate { .. })));
    assert!(!response.iter().any(|message| matches!(
        message,
        S2cMsg::MoveResult {
            accepted: false,
            ..
        }
    )));
    no_manual_stop(&response);
    assert!(std::iter::from_fn(|| map_events.try_recv().ok())
        .all(|event| !matches!(event, S2cMsg::PlayerRun { .. })));
    {
        let world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        assert_eq!((runtime.run_id, runtime.revision), (run_id, revision));
        assert_eq!(
            world.assistant_navigations[&fixture.player.name].pending_destination,
            None
        );
    }
    let movement_id = assert_next_source_callback_continues(&mut fixture, run_id, revision).await;
    assert!(
        std::iter::from_fn(|| map_events.try_recv().ok()).any(|event| matches!(
            event,
            S2cMsg::ActorRunReaffirmed { reaffirmed }
                if reaffirmed.movement_id == movement_id
                    && reaffirmed.run_id == run_id
                    && reaffirmed.assistant_runtime_revision == revision
                    && (reaffirmed.destination.x, reaffirmed.destination.y) == SOURCE_DESTINATION
        ))
    );
}

#[tokio::test]
async fn accepted_manual_item_use_retains_assistant_through_next_natural_callback() {
    // Arrange: a source food item is available while Assistant owns a live
    // random-roam route. Item use is an ordinary client command, not Stop().
    let mut fixture = active_roam_session().await;
    let potion = fixture
        .world
        .lease()
        .await
        .data
        .items
        .new_slot("小还丹", 2)
        .unwrap();
    fixture.player.inventory.bag[0] = Some(potion);
    let (run_id, revision) = {
        let world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        (runtime.run_id, runtime.revision)
    };

    // Act: use the item through the authenticated session dispatch.
    let response = fixture
        .send(C2sMsg::UseItem {
            container: ItemContainer::Bag,
            slot: 0,
        })
        .await;

    // Assert: the item is consumed, but the Assistant run is not cancelled.
    assert!(response.iter().any(|message| matches!(
        message,
        S2cMsg::ActionResult {
            kind: ActionKind::ItemUse,
            result: ActionResultKind::Accepted,
            item_name,
            quantity: 1,
            ..
        } if item_name == "小还丹"
    )));
    no_manual_stop(&response);
    assert_eq!(
        fixture.player.inventory.bag[0].as_ref().unwrap().quantity,
        1
    );
    assert!(fixture.player.effects.food_total[0] > 0);
    {
        let world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        assert_eq!((runtime.run_id, runtime.revision), (run_id, revision));
    }
    assert_next_source_callback_continues(&mut fixture, run_id, revision).await;
}

#[tokio::test]
async fn rejected_manual_item_use_retains_assistant_through_next_natural_callback() {
    // Arrange: a forged container is rejected before it can use a source item.
    let mut fixture = active_roam_session().await;
    let (run_id, revision) = {
        let world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        (runtime.run_id, runtime.revision)
    };

    // Act: dispatch the invalid item-use command through the full session.
    let response = fixture
        .send(C2sMsg::UseItem {
            container: ItemContainer::Unspecified,
            slot: u8::MAX,
        })
        .await;

    // Assert: rejection does not revoke Assistant or replace its natural tick.
    assert!(response.iter().any(|message| matches!(
        message,
        S2cMsg::ActionResult {
            kind: ActionKind::ItemUse,
            result: ActionResultKind::Rejected,
            reason,
            ..
        } if reason == "item-use-container-forbidden"
    )));
    no_manual_stop(&response);
    {
        let world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        assert_eq!((runtime.run_id, runtime.revision), (run_id, revision));
    }
    assert_next_source_callback_continues(&mut fixture, run_id, revision).await;
}

#[tokio::test]
async fn accepted_manual_inventory_move_retains_assistant_through_next_natural_callback() {
    // Arrange: a source bag stack is moved while Assistant owns a live roam
    // route. Inventory rearrangement is a client action, not Stop().
    let mut fixture = active_roam_session().await;
    let item = fixture
        .world
        .lease()
        .await
        .data
        .items
        .new_slot("小还丹", 2)
        .unwrap();
    fixture.player.inventory.bag[0] = Some(item);
    let (run_id, revision) = {
        let world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        (runtime.run_id, runtime.revision)
    };

    // Act: dispatch a valid bag move through the authenticated session.
    let response = fixture
        .send(C2sMsg::MoveItem {
            from_container: ItemContainer::Bag,
            from_slot: 0,
            to_container: ItemContainer::Bag,
            to_slot: 1,
        })
        .await;

    // Assert: the stack moves without replacing the Assistant run or its
    // next naturally admitted MainLoop decision.
    assert!(response.iter().any(|message| matches!(
        message,
        S2cMsg::ActionResult {
            kind: ActionKind::ItemMove,
            result: ActionResultKind::Accepted,
            item_name,
            quantity: 2,
            ..
        } if item_name == "小还丹"
    )));
    no_manual_stop(&response);
    assert!(fixture.player.inventory.bag[0].is_none());
    let moved = fixture.player.inventory.bag[1].as_ref().unwrap();
    assert_eq!((moved.name.as_str(), moved.quantity), ("小还丹", 2));
    {
        let world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        assert_eq!((runtime.run_id, runtime.revision), (run_id, revision));
    }
    assert_next_source_callback_continues(&mut fixture, run_id, revision).await;
}

#[tokio::test]
async fn rejected_manual_inventory_move_retains_assistant_through_next_natural_callback() {
    // Arrange: an empty bag source must fail without changing inventory or
    // revoking Assistant's live roam route.
    let mut fixture = active_roam_session().await;
    let before_bag = fixture.player.inventory.bag.clone();
    let (run_id, revision) = {
        let world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        (runtime.run_id, runtime.revision)
    };

    // Act: dispatch the invalid move through the authenticated session.
    let response = fixture
        .send(C2sMsg::MoveItem {
            from_container: ItemContainer::Bag,
            from_slot: 0,
            to_container: ItemContainer::Bag,
            to_slot: 1,
        })
        .await;

    // Assert: rejection leaves both inventory and Assistant ownership intact
    // through the next naturally admitted MainLoop callback.
    assert!(response.iter().any(|message| matches!(
        message,
        S2cMsg::ActionResult {
            kind: ActionKind::ItemMove,
            result: ActionResultKind::Rejected,
            reason,
            ..
        } if reason == "empty-source-slot"
    )));
    no_manual_stop(&response);
    assert_eq!(fixture.player.inventory.bag, before_bag);
    {
        let world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        assert_eq!((runtime.run_id, runtime.revision), (run_id, revision));
    }
    assert_next_source_callback_continues(&mut fixture, run_id, revision).await;
}

#[tokio::test]
async fn accepted_source_manual_sit_keeps_assistant_until_next_natural_callback() {
    // Arrange: KmNpc::DoSit only sends a packet from NPC_STAND. A manual
    // SitDown while physically running is a local no-op, not this fixture.
    let mut fixture = Fixture::new(true).await;
    session_tick(&mut fixture, Duration::ZERO).await;
    let (run_id, revision) = {
        let world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        (runtime.run_id, runtime.revision)
    };

    // Act: source-valid manual Sit is dispatched during an active Assistant.
    let response = fixture.send(C2sMsg::Sit).await;

    // Assert: the physical pose changes, but m_Running / run identity do not.
    assert_eq!(fixture.player.actor.entity_state, EntityState::Sit);
    no_manual_stop(&response);
    {
        let world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        assert_eq!((runtime.run_id, runtime.revision), (run_id, revision));
    }
    let early = session_tick(&mut fixture, Duration::from_millis(999)).await;
    no_manual_stop(&early);
    assert_eq!(fixture.player.actor.entity_state, EntityState::Sit);
    assert_eq!(
        fixture.world.lease().await.assistant_runtimes[&fixture.player.name]
            .statistics
            .running_ms,
        0
    );
    let callback = session_tick(&mut fixture, Duration::from_millis(1)).await;
    no_manual_stop(&callback);
    let world = fixture.world.lease().await;
    let runtime = &world.assistant_runtimes[&fixture.player.name];
    assert_eq!((runtime.run_id, runtime.revision), (run_id, revision));
    assert_eq!(runtime.statistics.running_ms, 1_000);
    assert_ne!(runtime.phase, Phase::Idle);
    assert!(
        world
            .assistant_navigations
            .contains_key(&fixture.player.name),
        "OnNormal should resume RandomMove on the first live source callback"
    );
}

#[tokio::test]
async fn seated_manual_mount_request_is_rejected_without_stopping_assistant() {
    // Arrange: Q/GetDownMount is local-only when the original NPC is not
    // standing (GameMain.cpp:3742-3747). Keep the server authoritative too:
    // an out-of-order or forged SetMount must not bypass that pose guard.
    let mut fixture = Fixture::new(true).await;
    fixture.player.inventory.equip[8] = Some(
        fixture
            .world
            .lease()
            .await
            .data
            .items
            .new_slot("浮云", 1)
            .unwrap(),
    );
    fixture.player.actor.entity_state = EntityState::Sit;
    session_tick(&mut fixture, Duration::ZERO).await;
    let (run_id, revision) = {
        let world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        (runtime.run_id, runtime.revision)
    };

    // Act: deliver the command directly through the authenticated session.
    let response = fixture.send(C2sMsg::SetMount { mounted: true }).await;

    // Assert: the original stand-only rule holds without revoking Assistant.
    assert!(response.iter().any(|message| matches!(
        message,
        S2cMsg::Chat { text, .. } if text == "只能在站立状态上下坐骑"
    )));
    assert_eq!(fixture.player.actor.entity_state, EntityState::Sit);
    assert!(!fixture.player.is_mounted());
    no_manual_stop(&response);
    {
        let world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        assert_eq!((runtime.run_id, runtime.revision), (run_id, revision));
    }
    let early = session_tick(&mut fixture, Duration::from_millis(999)).await;
    no_manual_stop(&early);
    assert_eq!(fixture.player.actor.entity_state, EntityState::Sit);
    let callback = session_tick(&mut fixture, Duration::from_millis(1)).await;
    no_manual_stop(&callback);
    let world = fixture.world.lease().await;
    let runtime = &world.assistant_runtimes[&fixture.player.name];
    assert_eq!((runtime.run_id, runtime.revision), (run_id, revision));
    assert_eq!(runtime.statistics.running_ms, 1_000);
    assert_ne!(runtime.phase, Phase::Idle);
}

#[tokio::test]
async fn obstructed_seated_mount_request_reports_obstacle_before_pose() {
    // Arrange: source GetDownMount checks the current obstacle before its
    // NPC_STAND gate, even when Q would be an attempt to mount.
    let mut fixture = Fixture::new(true).await;
    fixture.player.inventory.equip[8] = Some(
        fixture
            .world
            .lease()
            .await
            .data
            .items
            .new_slot("浮云", 1)
            .unwrap(),
    );
    fixture.player.actor.entity_state = EntityState::Sit;
    let mut cells = vec![0; 64 * 64];
    cells[3 * 64 + 1] = crate::passability::LOW_OBST;
    fixture
        .world
        .lease()
        .await
        .data_mut()
        .passability
        .insert_test_map(&fixture.player.location.map, 64, 64, cells);
    session_tick(&mut fixture, Duration::ZERO).await;

    // Act: Web Q sends SetMount even when source Q would reject locally.
    let response = fixture.send(C2sMsg::SetMount { mounted: true }).await;

    // Assert: the source's earlier obstacle reason wins over seated posture.
    assert!(response.iter().any(|message| matches!(
        message,
        S2cMsg::Chat { text, .. } if text == "不能在这里下坐骑"
    )));
    assert!(!fixture.player.is_mounted());
    no_manual_stop(&response);
}

#[tokio::test]
async fn mounted_stand_dismounts_without_stopping_assistant() {
    // Arrange: MountedStand is the Web appearance equivalent of source
    // NPC_STAND with its mount bit set, so Q must still allow dismounting.
    let mut fixture = Fixture::new(true).await;
    fixture.mounted().await;
    fixture.player.actor.entity_state = EntityState::MountedStand;
    session_tick(&mut fixture, Duration::ZERO).await;
    let (run_id, revision) = {
        let world = fixture.world.lease().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        (runtime.run_id, runtime.revision)
    };

    // Act: dispatch the ordinary mount toggle through the full session.
    let response = fixture.send(C2sMsg::SetMount { mounted: false }).await;

    // Assert: dismount is accepted, but the Assistant run still owns its tick.
    assert!(!fixture.player.is_mounted());
    assert!(!response.iter().any(|message| matches!(
        message,
        S2cMsg::Chat { text, .. } if text == "只能在站立状态上下坐骑"
    )));
    no_manual_stop(&response);
    let early = session_tick(&mut fixture, Duration::from_millis(999)).await;
    no_manual_stop(&early);
    let callback = session_tick(&mut fixture, Duration::from_millis(1)).await;
    no_manual_stop(&callback);
    let world = fixture.world.lease().await;
    let runtime = &world.assistant_runtimes[&fixture.player.name];
    assert_eq!((runtime.run_id, runtime.revision), (run_id, revision));
    assert_eq!(runtime.statistics.running_ms, 1_000);
    assert_ne!(runtime.phase, Phase::Idle);
}
