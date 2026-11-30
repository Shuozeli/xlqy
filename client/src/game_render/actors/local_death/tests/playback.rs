use super::super::Playback;
use crate::game_render::source_actor_action_frame_held;
use xlqy_core::{Sprite, SpriteAction};

fn death_sprite() -> Sprite {
    Sprite {
        actions: vec![SpriteAction {
            name: "死亡".into(),
            frames: 10,
            frame_ms: 80,
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn ready_death_starts_at_zero_and_holds_last_frame_without_looping() {
    // Arrange
    let mut clock = Playback::default();
    let sprite = death_sprite();
    // Act
    let frames = [1_000, 1_080, 1_720, 1_800, 3_000, 60_000].map(|now| {
        let phase = clock.phase_ms("Alice", true, true, now).unwrap();
        source_actor_action_frame_held(Some(&sprite), "死亡", phase)
    });
    // Assert
    assert_eq!(
        frames,
        [Some(0), Some(1), Some(9), Some(9), Some(9), Some(9)]
    );
}

#[test]
fn delayed_images_do_not_consume_any_death_frames_before_ready() {
    // Arrange
    let mut clock = Playback::default();
    // Act
    let phases = [
        (true, false, 1_000),
        (true, false, 9_000),
        (true, true, 10_000),
        (true, true, 10_080),
    ]
    .map(|(dead, ready, now)| clock.phase_ms("Alice", dead, ready, now));
    // Assert
    assert_eq!(phases, [Some(0), Some(0), Some(0), Some(80)]);
}

#[test]
fn revival_clears_latch_and_same_character_second_death_restarts() {
    // Arrange
    let mut clock = Playback::default();
    // Act
    let phases = [
        (true, 1_000),
        (true, 5_000),
        (false, 6_000),
        (false, 6_500),
        (true, 7_000),
        (true, 7_080),
    ]
    .map(|(dead, now)| clock.phase_ms("Alice", dead, true, now));
    // Assert
    assert_eq!(
        phases,
        [Some(0), Some(4_000), None, None, Some(0), Some(80)]
    );
}

#[test]
fn character_change_does_not_inherit_finished_death() {
    // Arrange
    let mut clock = Playback::default();
    clock.phase_ms("Alice", true, true, 100);
    // Act
    let phase = clock.phase_ms("Bob", true, true, 10_000);
    // Assert
    assert_eq!(phase, Some(0));
}

#[test]
fn delayed_or_stale_readiness_does_not_restart_an_active_death_clock() {
    // Arrange
    let mut clock = Playback::default();
    clock.phase_ms("Alice", true, true, 1_000);
    // Act
    let phases = [(false, 1_080), (true, 1_160), (true, 999)]
        .map(|(ready, now)| clock.phase_ms("Alice", true, ready, now));
    // Assert
    assert_eq!(phases, [Some(80), Some(160), Some(0)]);
}

#[test]
fn revival_while_still_loading_cancels_the_pending_death() {
    // Arrange
    let mut clock = Playback::default();
    clock.phase_ms("Alice", true, false, 100);
    // Act
    let phase = clock.phase_ms("Alice", false, true, 200);
    // Assert
    assert_eq!(phase, None);
}
