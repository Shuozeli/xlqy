//! Real C2s Move handling against the selected source's RecvSpcPos contract.

use super::*;
use crate::{
    passability::PassabilityMap,
    simulation_clock::controlled_clock_at,
    world::{MapInstance, World},
};
use std::{sync::Arc, time::Duration};
use tokio::sync::Mutex;

mod parity_fixes;
mod xianxia_arrival;

const MAP: &str = "checkpoint-open-map";
const START: (u16, u16) = (640, 320);

struct Fixture {
    player: PlayerState,
    world: SharedWorld,
    visibility: SessionVisibility,
}

fn fixture() -> Fixture {
    let mut passability = PassabilityMap::new();
    passability.insert_test_map(MAP, 64, 64, vec![0; 64 * 64]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    let clock = controlled_clock_at(1_000_000);
    clock.pause().expect("pause checkpoint fixture clock");
    world.set_simulation_clock(clock.clone());
    world.maps.insert(MAP.into(), MapInstance::new(MAP.into()));
    let mut player = PlayerState {
        name: "检查点测试者".into(),
        map: MAP.into(),
        x: START.0,
        y: START.1,
        speed: 4,
        life: 100,
        life_max: 100,
        entity_state: EntityState::Stand,
        ..PlayerState::default()
    };
    movement::reset_runtime(&mut player, world.movement_timer_epoch, clock.now());
    world.online.insert(player.name.clone(), player.clone());
    let visibility = SessionVisibility::new(&player.name, MAP, player.x, player.y, &[]);
    Fixture {
        player,
        world: Arc::new(Mutex::new(world)),
        visibility,
    }
}

async fn send(fixture: &mut Fixture, msg: C2sMsg) -> Vec<S2cMsg> {
    let mut bytes = Vec::new();
    handle_msg(
        msg,
        &mut fixture.player,
        &fixture.world,
        "invalid://no-storage",
        &mut bytes,
        &mut None,
        &mut fixture.visibility,
    )
    .await
    .expect("handle checkpoint command");
    let mut frames = Vec::new();
    let mut offset = 0;
    while offset < bytes.len() {
        let size = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize + 4;
        frames.push(xlqy3_shared::encode::decode_s2c(&bytes[offset..offset + size]).unwrap());
        offset += size;
    }
    frames
}

async fn start_run(fixture: &mut Fixture) {
    let speed = movement::authoritative_speed(&fixture.player);
    let _ = send(
        fixture,
        C2sMsg::Run {
            x: START.0,
            y: START.1,
            dest_x: 960,
            dest_y: START.1,
            speed,
        },
    )
    .await;
    assert!(fixture.player.move_running);
    assert_eq!(fixture.player.entity_state, EntityState::Run);
}

async fn move_to(fixture: &mut Fixture, x: u16, y: u16) -> Vec<S2cMsg> {
    send(
        fixture,
        C2sMsg::Move {
            dest_x: x,
            dest_y: y,
        },
    )
    .await
}

fn move_result(frames: &[S2cMsg]) -> Option<(u16, u16, bool)> {
    frames.iter().find_map(|frame| match frame {
        S2cMsg::MoveResult { x, y, accepted } => Some((*x, *y, *accepted)),
        _ => None,
    })
}

#[tokio::test]
async fn checkpoint_session_ignores_position_when_not_running_or_jumping() {
    // Arrange
    let mut f = fixture();

    // Act
    let frames = move_to(&mut f, START.0 + 64, START.1).await;

    // Assert
    assert_eq!((f.player.x, f.player.y), START);
    assert_eq!(move_result(&frames), None);
    assert_eq!(f.world.lock().await.online[&f.player.name].x, START.0);
}

#[tokio::test]
async fn checkpoint_session_accepts_exact_horizontal_and_vertical_source_limits() {
    // Arrange
    let mut f = fixture();
    start_run(&mut f).await;

    // Act
    let frames = move_to(&mut f, START.0 + 128, START.1 + 64).await;

    // Assert
    assert_eq!(move_result(&frames), Some((768, 384, true)));
    assert_eq!((f.player.x, f.player.y), (768, 384));
    assert_eq!(f.player.move_checkpoints, 1);
    let world = f.world.lock().await;
    assert_eq!(
        (
            world.online[&f.player.name].x,
            world.online[&f.player.name].y
        ),
        (768, 384)
    );
    assert_eq!(world.online[&f.player.name].move_checkpoints, 1);
}

#[tokio::test]
async fn checkpoint_session_rolls_back_to_latest_run_start_after_too_large_step() {
    // Arrange
    let mut f = fixture();
    start_run(&mut f).await;
    assert_eq!(
        move_result(&move_to(&mut f, 704, 320).await),
        Some((704, 320, true))
    );

    // Act
    let frames = move_to(&mut f, 833, 320).await;

    // Assert
    assert_eq!(move_result(&frames), Some((START.0, START.1, false)));
    assert_eq!((f.player.x, f.player.y), START);
    assert_eq!(f.player.move_checkpoints, 1);
    let online = &f.world.lock().await.online[&f.player.name];
    assert_eq!((online.x, online.y), START);
}

#[tokio::test]
async fn checkpoint_session_rolls_back_when_vertical_step_exceeds_source_limit() {
    // Arrange
    let mut f = fixture();
    start_run(&mut f).await;

    // Act
    let frames = move_to(&mut f, START.0, START.1 + 65).await;

    // Assert
    assert_eq!(move_result(&frames), Some((START.0, START.1, false)));
    assert_eq!((f.player.x, f.player.y), START);
    assert_eq!(f.player.move_checkpoints, 0);
    let online = &f.world.lock().await.online[&f.player.name];
    assert_eq!((online.x, online.y), START);
}

#[tokio::test]
async fn checkpoint_session_rolls_back_when_run_budget_is_exhausted() {
    // Arrange
    let mut f = fixture();
    start_run(&mut f).await;
    for x in [656, 672, 688, 704] {
        assert_eq!(
            move_result(&move_to(&mut f, x, 320).await),
            Some((x, 320, true))
        );
    }

    // Act
    let frames = move_to(&mut f, 720, 320).await;

    // Assert
    assert_eq!(move_result(&frames), Some((START.0, START.1, false)));
    assert_eq!((f.player.x, f.player.y), START);
    assert_eq!(f.player.move_checkpoints, 4);
    assert_eq!(f.world.lock().await.online[&f.player.name].x, START.0);
}

#[tokio::test]
async fn checkpoint_session_reopens_run_budget_at_shared_second_boundary() {
    // Arrange
    let mut f = fixture();
    f.world
        .lock()
        .await
        .simulation_clock
        .advance(Duration::from_millis(900))
        .expect("approach shared source second");
    start_run(&mut f).await;
    for x in [656, 672, 688, 704] {
        let _ = move_to(&mut f, x, 320).await;
    }
    f.world
        .lock()
        .await
        .simulation_clock
        .advance(Duration::from_millis(100))
        .expect("advance shared source second");

    // Act
    let frames = move_to(&mut f, 720, 320).await;

    // Assert
    assert_eq!(move_result(&frames), Some((720, 320, true)));
    assert_eq!(f.player.move_checkpoints, 1);
    assert_eq!(
        f.world.lock().await.online[&f.player.name].move_checkpoints,
        1
    );
}

#[tokio::test]
async fn checkpoint_session_jump_bypasses_run_cap_but_counts_accepted_position() {
    // Arrange
    let mut f = fixture();
    f.player.entity_state = EntityState::Jump;
    f.player.move_checkpoints = 4;
    // A server-accepted C2sJump records the flight its checkpoints follow.
    let deadline = f.world.lock().await.simulation_clock.now() + Duration::from_secs(1);
    f.player.jump.flight = Some(xlqy3_shared::jump::JumpFlight {
        from: (f.player.x, f.player.y),
        to: (700, f.player.y),
        distance: 700 - i32::from(f.player.x),
        progress: 0,
        deadline,
    });
    {
        let mut world = f.world.lock().await;
        world.online.insert(f.player.name.clone(), f.player.clone());
    }

    // Act
    let frames = move_to(&mut f, 656, 320).await;

    // Assert
    assert_eq!(move_result(&frames), Some((656, 320, true)));
    assert_eq!(f.player.move_checkpoints, 5);
    let online = &f.world.lock().await.online[&f.player.name];
    assert_eq!((online.x, online.move_checkpoints), (656, 5));
}
