//! Real C2s Move handling against the selected source's RecvSpcPos contract.

use super::*;
use crate::{
    passability::PassabilityMap,
    world::{MapInstance, World},
};
use engine_clock::controlled_clock_at;
use std::time::Duration;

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
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: START.0,
            y: START.1,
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
            entity_state: EntityState::Stand,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    movement::reset_runtime(&mut player, world.movement_timer_epoch, clock.now());
    world.online.insert(player.name.clone(), player.clone());
    let visibility =
        SessionVisibility::new(&player.name, MAP, player.location.x, player.location.y, &[]);
    Fixture {
        player,
        world: crate::world::share(world),
        visibility,
    }
}

async fn send(fixture: &mut Fixture, msg: C2sMsg) -> Vec<S2cMsg> {
    let mut bytes = crate::session::Out::new();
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
    let frames = crate::session::outgoing::game_messages(&bytes);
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
    assert!(fixture.player.motion.move_running);
    assert_eq!(fixture.player.actor.entity_state, EntityState::Run);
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
    assert_eq!((f.player.location.x, f.player.location.y), START);
    assert_eq!(move_result(&frames), None);
    assert_eq!(
        f.world.lease().await.online[&f.player.name].location.x,
        START.0
    );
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
    assert_eq!((f.player.location.x, f.player.location.y), (768, 384));
    assert_eq!(f.player.motion.move_checkpoints, 1);
    let world = f.world.lease().await;
    assert_eq!(
        (
            world.online[&f.player.name].location.x,
            world.online[&f.player.name].location.y
        ),
        (768, 384)
    );
    assert_eq!(world.online[&f.player.name].motion.move_checkpoints, 1);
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
    assert_eq!((f.player.location.x, f.player.location.y), START);
    assert_eq!(f.player.motion.move_checkpoints, 1);
    let online = &f.world.lease().await.online[&f.player.name];
    assert_eq!((online.location.x, online.location.y), START);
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
    assert_eq!((f.player.location.x, f.player.location.y), START);
    assert_eq!(f.player.motion.move_checkpoints, 0);
    let online = &f.world.lease().await.online[&f.player.name];
    assert_eq!((online.location.x, online.location.y), START);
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
    assert_eq!((f.player.location.x, f.player.location.y), START);
    assert_eq!(f.player.motion.move_checkpoints, 4);
    assert_eq!(
        f.world.lease().await.online[&f.player.name].location.x,
        START.0
    );
}

#[tokio::test]
async fn checkpoint_session_reopens_run_budget_at_shared_second_boundary() {
    // Arrange
    let mut f = fixture();
    f.world
        .lease()
        .await
        .simulation_clock
        .advance(Duration::from_millis(900))
        .expect("approach shared source second");
    start_run(&mut f).await;
    for x in [656, 672, 688, 704] {
        let _ = move_to(&mut f, x, 320).await;
    }
    f.world
        .lease()
        .await
        .simulation_clock
        .advance(Duration::from_millis(100))
        .expect("advance shared source second");

    // Act
    let frames = move_to(&mut f, 720, 320).await;

    // Assert
    assert_eq!(move_result(&frames), Some((720, 320, true)));
    assert_eq!(f.player.motion.move_checkpoints, 1);
    assert_eq!(
        f.world.lease().await.online[&f.player.name]
            .motion
            .move_checkpoints,
        1
    );
}

#[tokio::test]
async fn checkpoint_session_jump_bypasses_run_cap_but_counts_accepted_position() {
    // Arrange
    let mut f = fixture();
    f.player.actor.entity_state = EntityState::Jump;
    f.player.motion.move_checkpoints = 4;
    // A server-accepted C2sJump records the flight its checkpoints follow.
    let deadline = f.world.lease().await.simulation_clock.now() + Duration::from_secs(1);
    f.player.jump.flight = Some(xlqy3_shared::jump::JumpFlight {
        from: (f.player.location.x, f.player.location.y),
        to: (700, f.player.location.y),
        distance: 700 - i32::from(f.player.location.x),
        progress: 0,
        deadline,
    });
    {
        let mut world = f.world.lease().await;
        world.online.insert(f.player.name.clone(), f.player.clone());
    }

    // Act
    let frames = move_to(&mut f, 656, 320).await;

    // Assert
    assert_eq!(move_result(&frames), Some((656, 320, true)));
    assert_eq!(f.player.motion.move_checkpoints, 5);
    let online = &f.world.lease().await.online[&f.player.name];
    assert_eq!(
        (online.location.x, online.motion.move_checkpoints),
        (656, 5)
    );
}
