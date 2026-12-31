//! An honest client must never be pulled back because a 减速 landed, ended or
//! made its speed budget smaller than one click (owner report 2026-12-16).

use super::*;
use crate::effects::{TIMER_SPEED, TIMER_SPEED_TIME};

/// A 减速 in force: the source slot stores the resulting speed.
async fn slow(fixture: &mut Fixture, speed: i32) {
    fixture.player.effects.timers[TIMER_SPEED] = speed;
    fixture.player.effects.timers[TIMER_SPEED_TIME] = 5;
    let effects = fixture.player.effects.clone();
    let mut world = fixture.world.lease().await;
    world
        .online
        .get_mut(&fixture.player.name)
        .expect("online runner")
        .effects = effects;
}

async fn give_stamina(fixture: &mut Fixture) {
    fixture.player.thew = 100;
    let mut world = fixture.world.lease().await;
    world
        .online
        .get_mut(&fixture.player.name)
        .expect("online runner")
        .thew = 100;
}

async fn advance(fixture: &Fixture, millis: u64) {
    fixture
        .world
        .lease()
        .await
        .simulation_clock
        .advance(Duration::from_millis(millis))
        .expect("advance the fixture clock");
}

async fn run_from(fixture: &mut Fixture, speed: u8) -> Vec<S2cMsg> {
    let (x, y) = (fixture.player.x, fixture.player.y);
    send(
        fixture,
        C2sMsg::Run {
            x,
            y,
            dest_x: 1_600,
            dest_y: y,
            speed,
        },
    )
    .await
}

#[tokio::test]
async fn a_slow_landing_mid_run_does_not_pull_the_runner_back() {
    // Arrange: two cells into a run at speed 4.
    let mut f = fixture();
    start_run(&mut f).await;
    move_to(&mut f, 704, 320).await;
    move_to(&mut f, 768, 320).await;
    slow(&mut f, 1).await;

    // Act: the cell already under way when the monster hit.
    let frames = move_to(&mut f, 832, 320).await;

    // Assert
    assert_eq!(move_result(&frames), Some((832, 320, true)));
}

#[tokio::test]
async fn a_jump_right_after_a_slow_takes_off_where_the_runner_is() {
    // Arrange
    let mut f = fixture();
    give_stamina(&mut f).await;
    start_run(&mut f).await;
    for x in [704, 768] {
        move_to(&mut f, x, 320).await;
    }
    slow(&mut f, 1).await;
    move_to(&mut f, 832, 320).await;

    // Act
    let frames = send(
        &mut f,
        C2sMsg::Jump {
            x: 850,
            y: 320,
            dest_x: 1_050,
            dest_y: 320,
        },
    )
    .await;

    // Assert
    assert_eq!(move_result(&frames), None);
    assert_eq!(f.player.entity_state, EntityState::Jump);
}

#[tokio::test]
async fn running_on_after_a_jump_is_not_charged_for_the_flight() {
    // Arrange: a slowed hero lands after four flight checkpoints.
    let mut f = fixture();
    give_stamina(&mut f).await;
    slow(&mut f, 1).await;
    let (x, y) = START;
    send(
        &mut f,
        C2sMsg::Jump {
            x,
            y,
            dest_x: x + 320,
            dest_y: y,
        },
    )
    .await;
    for step in [80, 160, 240, 280] {
        move_to(&mut f, x + step, y).await;
    }
    run_from(&mut f, 1).await;

    // Act
    let frames = move_to(&mut f, x + 300, y).await;

    // Assert
    assert_eq!(move_result(&frames), Some((x + 300, y, true)));
}

#[tokio::test]
async fn short_steps_at_speed_one_fit_the_distance_budget() {
    // Arrange: clicking around while slowed reports several short legs.
    let mut f = fixture();
    slow(&mut f, 1).await;
    run_from(&mut f, 1).await;
    advance(&f, 3_000).await;
    move_to(&mut f, 660, 320).await;

    // Act
    let frames = move_to(&mut f, 690, 320).await;

    // Assert
    assert_eq!(move_result(&frames), Some((690, 320, true)));
}

#[tokio::test]
async fn a_run_claiming_the_speed_of_a_moment_ago_still_starts() {
    // Arrange: the 减速 landed while this Run was on its way.
    let mut f = fixture();
    run_from(&mut f, 4).await;
    move_to(&mut f, 704, 320).await;
    send(
        &mut f,
        C2sMsg::Stand {
            x: 704,
            y: 320,
            direction: 6,
            appearance_action: 0,
            contact_name: String::new(),
        },
    )
    .await;
    slow(&mut f, 1).await;

    // Act
    let frames = run_from(&mut f, 4).await;

    // Assert
    assert_eq!(move_result(&frames), None);
    assert_eq!(f.player.entity_state, EntityState::Run);
}

#[tokio::test]
async fn a_long_slow_still_limits_a_client_that_keeps_the_old_speed() {
    // Arrange: the 减速 has been known for well over the grace period.
    let mut f = fixture();
    start_run(&mut f).await;
    move_to(&mut f, 704, 320).await;
    slow(&mut f, 1).await;
    move_to(&mut f, 768, 320).await;
    advance(&f, 4_000).await;

    // Act: twelve more cells at once; what was saved up at speed 1 runs out.
    let mut last = (768, 320);
    let mut refused = None;
    for step in 1..=12 {
        match move_result(&move_to(&mut f, 768 + step * 64, 320).await) {
            Some((x, y, true)) => last = (x, y),
            other => {
                refused = other;
                break;
            }
        }
    }

    // Assert: held at the last accepted cell, not at the start of the run.
    assert_eq!(refused, Some((last.0, last.1, false)));
}
