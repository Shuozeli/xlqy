use super::fixture::Fixture;
use crate::assistant::Phase;
use std::time::Duration;
use xlqy3_shared::{encode::decode_s2c, models::*};

async fn source_tick(fixture: &mut Fixture, elapsed: Duration) -> Vec<S2cMsg> {
    fixture
        .world
        .lock()
        .await
        .simulation_clock
        .advance(elapsed)
        .unwrap();
    let mut visibility = crate::world::SessionVisibility::new(
        &fixture.player.name,
        &fixture.player.map,
        fixture.player.x,
        fixture.player.y,
        &[],
    );
    let mut bytes = Vec::new();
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
    let mut cursor = 0;
    let mut messages = Vec::new();
    while cursor < bytes.len() {
        let len = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize + 4;
        messages.push(decode_s2c(&bytes[cursor..cursor + len]).unwrap());
        cursor += len;
    }
    messages
}

async fn dead_assistant() -> (Fixture, u64, u64) {
    let mut fixture = Fixture::new(true).await;
    fixture.player.level = 1;
    fixture.player.gold = 1_000;
    source_tick(&mut fixture, Duration::ZERO).await;
    let (run_id, revision) = {
        let world = fixture.world.lock().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        (runtime.run_id, runtime.revision)
    };
    crate::death::enter_death_state(&mut fixture.player);
    source_tick(&mut fixture, Duration::from_secs(1)).await;
    (fixture, run_id, revision)
}

#[tokio::test]
async fn death_pauses_but_does_not_stop_the_source_assistant_run() {
    // Arrange: original Assistant.cpp::MainLoop returns on NPC_DIE before
    // checking m_Running or advancing its run statistics.
    let mut fixture = Fixture::new(true).await;
    source_tick(&mut fixture, Duration::ZERO).await;
    let (run_id, revision) = {
        let world = fixture.world.lock().await;
        let runtime = &world.assistant_runtimes[&fixture.player.name];
        (runtime.run_id, runtime.revision)
    };
    crate::death::enter_death_state(&mut fixture.player);

    // Act: deliver the next natural one-second MainLoop callback while dead.
    let response = source_tick(&mut fixture, Duration::from_secs(1)).await;

    // Assert: death is a pause, not an explicit Assistant Stop/Run reset.
    let world = fixture.world.lock().await;
    let runtime = &world.assistant_runtimes[&fixture.player.name];
    assert_eq!((runtime.run_id, runtime.revision), (run_id, revision));
    assert_eq!(runtime.phase, Phase::Suspended);
    assert_eq!(runtime.statistics.running_ms, 0);
    assert!(!response.iter().any(|message| matches!(
        message,
        S2cMsg::AssistantStateChanged {
            reason: AssistantRuntimeStopReason::ManualOverride,
            ..
        }
    )));
}

#[tokio::test]
async fn accepted_paid_revival_resumes_the_same_run_on_next_natural_callback() {
    // Arrange: the character is dead and one source callback has suspended
    // work, but Assistant.cpp never cleared m_Running.
    let (mut fixture, run_id, revision) = dead_assistant().await;
    assert_eq!(
        fixture.world.lock().await.assistant_runtimes[&fixture.player.name].phase,
        Phase::Suspended
    );

    // Act: source on-site revival is dispatched through the authenticated
    // session and the following one-second callback is admitted normally.
    let response = fixture
        .send(C2sMsg::Revive {
            method: crate::death::REVIVE_ONSITE_FULL,
        })
        .await;
    let early = source_tick(&mut fixture, Duration::from_millis(999)).await;
    let callback = source_tick(&mut fixture, Duration::from_millis(1)).await;

    // Assert: revive does not synthesize a new run or an early decision; the
    // ordinary next MainLoop continues the same Assistant identity.
    assert!(response.iter().any(|message| matches!(
        message,
        S2cMsg::ActionResult {
            kind: ActionKind::Revive,
            result: ActionResultKind::Accepted,
            ..
        }
    )));
    assert!(!response.iter().any(|message| matches!(
        message,
        S2cMsg::AssistantStateChanged {
            reason: AssistantRuntimeStopReason::ManualOverride,
            ..
        }
    )));
    assert!(!early
        .iter()
        .any(|message| matches!(message, S2cMsg::AssistantStateChanged { .. })));
    let world = fixture.world.lock().await;
    let runtime = &world.assistant_runtimes[&fixture.player.name];
    assert!(!fixture.player.dead);
    assert_eq!((runtime.run_id, runtime.revision), (run_id, revision));
    assert_ne!(runtime.phase, Phase::Idle);
    assert_ne!(runtime.phase, Phase::Suspended);
    assert_eq!(runtime.statistics.running_ms, 1_000);
    assert!(!callback.iter().any(|message| matches!(
        message,
        S2cMsg::AssistantStateChanged {
            reason: AssistantRuntimeStopReason::ManualOverride,
            ..
        }
    )));
}

#[tokio::test]
async fn direct_return_to_city_revive_leaves_usable_life() {
    // Arrange
    let (mut fixture, _, _) = dead_assistant().await;
    assert_eq!(fixture.player.life, 0);

    // Act
    let response = fixture
        .send(C2sMsg::Revive {
            method: crate::death::REVIVE_RETURN_CITY,
        })
        .await;

    // Assert
    assert!(response.iter().any(|message| matches!(
        message,
        S2cMsg::ActionResult {
            kind: ActionKind::Revive,
            result: ActionResultKind::Accepted,
            ..
        }
    )));
    assert!(!fixture.player.dead);
    assert_eq!(fixture.player.life, 10);
}

#[tokio::test]
async fn direct_weak_onsite_revive_leaves_usable_life() {
    // Arrange
    let (mut fixture, _, _) = dead_assistant().await;

    // Act
    fixture
        .send(C2sMsg::Revive {
            method: crate::death::REVIVE_ONSITE_WEAK,
        })
        .await;

    // Assert
    assert!(!fixture.player.dead);
    assert_eq!(fixture.player.life, 10);
}
