use bevy::prelude::*;
use xlqy_core::jump::JumpRefusal;

use super::update::{advance, start};
use super::{draw_position, wants_jump};
use crate::{MapGrid, Walker};
use xlqy_core::navigation::source_path::{ObstacleClass, SourceObstacleGrid};

const TICK: f32 = 0.04;

fn walker() -> Walker {
    let mut walker = Walker::default();
    walker.pos = Vec2::new(320.0, 320.0);
    walker
}

fn world() -> xlqy_core::WorldSnapshot {
    let mut world = xlqy_core::WorldSnapshot::default();
    world.char.name = "跳杀者".into();
    world.char.thew = [100, 100];
    world
}

fn jump_to(
    walker: &mut Walker,
    world: &xlqy_core::WorldSnapshot,
    grid: &MapGrid,
    now: f64,
) -> (Result<(), JumpRefusal>, Vec<Vec<u8>>) {
    let mut sent = Vec::new();
    let result = start(
        walker,
        world,
        grid,
        Vec2::new(720.0, 320.0),
        now,
        &mut |bytes| sent.push(bytes),
    );
    (result, sent)
}

#[test]
fn alt_without_ctrl_requests_a_jump() {
    // Arrange
    let mut alt = ButtonInput::<KeyCode>::default();
    alt.press(KeyCode::AltRight);
    let mut both = alt.clone();
    both.press(KeyCode::ControlRight);

    // Act
    let wants = [
        wants_jump(&alt),
        wants_jump(&both),
        wants_jump(&ButtonInput::default()),
    ];

    // Assert
    assert_eq!(wants, [true, false, false]);
}

#[test]
fn an_accepted_jump_sends_c2s_jump_and_replaces_the_run() {
    // Arrange
    let mut walker = walker();
    walker.run_active = true;
    walker.target = Some(Vec2::new(400.0, 400.0));

    // Act
    let (result, sent) = jump_to(&mut walker, &world(), &MapGrid::default(), 5.0);

    // Assert
    assert_eq!(result, Ok(()));
    assert_eq!(sent.len(), 1);
    let kind = xlqy_wire::c2s_message_kind(&sent[0]).unwrap();
    assert_eq!(
        kind,
        xlqy_wire::proto::wrapper::xlqy3::proto::AnyC2s::C2sJump.0
    );
    assert!(!walker.run_active && walker.target.is_none());
    assert_eq!(walker.act, "跳跃");
    assert!(walker.control.in_flight());
    assert_eq!(walker.control.jump_cooldown_ticks(), 75);
}

#[test]
fn low_stamina_refuses_without_sending() {
    // Arrange
    let mut walker = walker();
    let mut world = world();
    world.char.thew = [39, 100];

    // Act
    let (result, sent) = jump_to(&mut walker, &world, &MapGrid::default(), 5.0);

    // Assert: 400 units cost 40 体力.
    assert_eq!(result, Err(JumpRefusal::Stamina));
    assert!(sent.is_empty());
    assert!(walker.jump.is_none());
}

#[test]
fn a_second_jump_inside_three_seconds_is_refused_locally() {
    // Arrange
    let mut walker = walker();
    let world = world();
    jump_to(&mut walker, &world, &MapGrid::default(), 5.0)
        .0
        .unwrap();
    advance(&mut walker, 1.0);
    advance(&mut walker, 1.0);
    advance(&mut walker, 1.0);
    advance(&mut walker, 1.0);
    walker.act.clear();
    walker.control.observe(Default::default(), 6.0);

    // Act
    let (result, _) = jump_to(&mut walker, &world, &MapGrid::default(), 6.0);

    // Assert
    assert_eq!(result, Err(JumpRefusal::Cooldown));
    assert_eq!(walker.control.status_text().as_deref(), Some("间隔 2秒"));
}

#[test]
fn mounted_and_walled_jumps_are_refused() {
    // Arrange
    let mut mounted = world();
    mounted.char.mount = true;
    // The map resource carries obstacles only as the packed source grid: one
    // wall cell at (8, 10), on the way from 320 to 720.
    let mut classes = vec![ObstacleClass::Passable; 20 * 20];
    classes[10 * 20 + 8] = ObstacleClass::MapObstacle;
    let grid = MapGrid {
        obstacles: SourceObstacleGrid::from_classes(20, 20, classes),
        ..Default::default()
    };

    // Act
    let refusals = [
        jump_to(&mut walker(), &mounted, &MapGrid::default(), 5.0).0,
        jump_to(&mut walker(), &world(), &grid, 5.0).0,
    ];

    // Assert
    assert_eq!(
        refusals,
        [Err(JumpRefusal::Mounted), Err(JumpRefusal::Blocked)]
    );
}

#[test]
fn the_flight_sends_checkpoints_on_the_source_cadence_and_lands() {
    // Arrange
    let mut walker = walker();
    jump_to(&mut walker, &world(), &MapGrid::default(), 5.0)
        .0
        .unwrap();

    // Act: twenty 40 ms ticks, one per frame.
    let checkpoints: Vec<(u16, u16)> = (0..20).flat_map(|_| advance(&mut walker, TICK)).collect();

    // Assert: Dt/8 = 50 per frame, landing at seven eighths (670).
    assert_eq!(
        checkpoints,
        [(420, 320), (520, 320), (620, 320), (670, 320)]
    );
    assert_eq!(walker.pos, Vec2::new(670.0, 320.0));
    assert!(walker.jump.is_none());
    assert!(!walker.control.in_flight());
}

#[test]
fn the_hero_is_drawn_lifted_mid_flight() {
    // Arrange
    let mut walker = walker();
    jump_to(&mut walker, &world(), &MapGrid::default(), 5.0)
        .0
        .unwrap();

    // Act: eight ticks reach frame 4 (Dy = 4).
    for _ in 0..8 {
        advance(&mut walker, TICK);
    }

    // Assert
    assert_eq!(draw_position(&walker), Vec2::new(470.0, 320.0 - 64.0));
}

#[test]
fn a_jump_refused_before_its_first_tick_does_not_fly() {
    // Arrange: the answer arrives while the hero still stands at take-off.
    let mut walker = walker();
    jump_to(&mut walker, &world(), &MapGrid::default(), 5.0)
        .0
        .unwrap();

    // Act
    crate::movement_sync::apply_move_result(&mut walker, (320, 320), false);
    let checkpoints = advance(&mut walker, TICK * 5.0);

    // Assert
    assert!(checkpoints.is_empty());
    assert_eq!(walker.pos, Vec2::new(320.0, 320.0));
    assert!(walker.act.is_empty());
    assert!(!walker.control.in_flight());
}

#[test]
fn a_server_correction_mid_flight_ends_the_jump_where_it_was_put() {
    // Arrange
    let mut walker = walker();
    jump_to(&mut walker, &world(), &MapGrid::default(), 5.0)
        .0
        .unwrap();
    advance(&mut walker, TICK * 6.0);
    walker.pos = Vec2::new(320.0, 320.0);

    // Act
    let checkpoints = advance(&mut walker, TICK);

    // Assert
    assert!(checkpoints.is_empty());
    assert!(walker.jump.is_none());
    assert_eq!(walker.pos, Vec2::new(320.0, 320.0));
    assert!(!walker.control.in_flight());
}
