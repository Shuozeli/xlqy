//! Real C2s Move handling against the selected source's RecvSpcPos contract.

use super::*;
use crate::{
    passability::PassabilityMap,
    world::{MapInstance, World},
};
use engine_clock::controlled_clock_at;
use std::time::Duration;

mod parity_fixes;
mod slowed_movement;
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
    assert_eq!(f.world.lease().await.online[&f.player.name].x, START.0);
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
    let world = f.world.lease().await;
    assert_eq!(
        (
            world.online[&f.player.name].x,
            world.online[&f.player.name].y
        ),
        (768, 384)
    );
    assert_eq!(world.online[&f.player.name].move_checkpoints, 1);
}

/// Farther than a player can run in the ten seconds the allowance saves up.
const FAR: (u16, u16) = (START.0 + 2_880, START.1);

#[tokio::test]
async fn a_jump_across_the_map_goes_back_to_the_last_accepted_position() {
    // Arrange
    let mut f = fixture();
    start_run(&mut f).await;
    assert_eq!(
        move_result(&move_to(&mut f, 704, 320).await),
        Some((704, 320, true))
    );

    // Act
    let frames = move_to(&mut f, FAR.0, FAR.1).await;

    // Assert
    assert_eq!(move_result(&frames), Some((704, 320, false)));
    assert_eq!((f.player.x, f.player.y), (704, 320));
    assert_eq!(f.player.move_checkpoints, 1);
    let online = &f.world.lease().await.online[&f.player.name];
    assert_eq!((online.x, online.y), (704, 320));
}

#[tokio::test]
async fn steps_that_arrive_together_after_a_stall_are_all_accepted() {
    // Arrange
    let mut f = fixture();
    start_run(&mut f).await;

    // Act: 20 cells in one moment.
    let mut refused = 0;
    for step in 1..=20 {
        let x = START.0 + step * 64;
        let result = move_result(&move_to(&mut f, x, START.1).await);
        refused += u32::from(result != Some((x, START.1, true)));
    }

    // Assert
    assert_eq!(refused, 0);
    assert_eq!(
        f.world.lease().await.online[&f.player.name].x,
        START.0 + 20 * 64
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
    assert_eq!(f.player.move_checkpoints, 1);
    assert_eq!(
        f.world.lease().await.online[&f.player.name].move_checkpoints,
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
    let deadline = f.world.lease().await.simulation_clock.now() + Duration::from_secs(1);
    f.player.jump.flight = Some(xlqy3_shared::jump::JumpFlight {
        from: (f.player.x, f.player.y),
        to: (700, f.player.y),
        distance: 700 - i32::from(f.player.x),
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
    assert_eq!(f.player.move_checkpoints, 5);
    let online = &f.world.lease().await.online[&f.player.name];
    assert_eq!((online.x, online.move_checkpoints), (656, 5));
}

#[tokio::test]
async fn a_held_client_can_resume_after_the_server_stood_without_a_jump() {
    let mut f = fixture();
    start_run(&mut f).await;
    send(
        &mut f,
        C2sMsg::Stand {
            x: START.0,
            y: START.1,
            direction: 2,
            appearance_action: 0,
            contact_name: String::new(),
        },
    )
    .await;
    let held_x = START.0 + 216;
    let ignored = move_to(&mut f, START.0 + 192, START.1).await;
    assert_eq!(move_result(&ignored), None);

    f.world
        .lease()
        .await
        .simulation_clock
        .advance(Duration::from_secs(1))
        .unwrap();
    let speed = movement::authoritative_speed(&f.player);
    send(
        &mut f,
        C2sMsg::Run {
            x: held_x,
            y: START.1,
            dest_x: 960,
            dest_y: START.1,
            speed,
        },
    )
    .await;
    assert_eq!(f.player.x, START.0, "Run alone must not move the player");
    let reply = move_to(&mut f, held_x, START.1).await;
    assert_eq!(move_result(&reply), Some((held_x, START.1, true)));
    assert_eq!(f.world.lease().await.online[&f.player.name].x, held_x);
}
