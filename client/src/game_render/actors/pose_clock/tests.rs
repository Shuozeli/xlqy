use super::*;

fn sprite() -> ui::Sprite {
    ui::Sprite {
        frames: 8,
        frame_ms: 120,
        actions: vec![
            ui::SpriteAction {
                name: "跑步".into(),
                frames: 10,
                frame_ms: 90,
                ..Default::default()
            },
            ui::SpriteAction {
                name: "骑站".into(),
                frames: 10,
                frame_ms: 160,
                ..Default::default()
            },
            ui::SpriteAction {
                name: "骑行".into(),
                frames: 10,
                frame_ms: 90,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn idle(mounted: bool, moving: bool) -> LocalPoseInput<'static> {
    LocalPoseInput {
        dead: false,
        on_sale: false,
        mounted,
        moving,
        preparation_action: None,
        act: "",
    }
}

fn cycle(
    clock: &mut PoseClock,
    pose: &str,
    start_ms: u64,
    step_ms: u64,
    samples: u64,
) -> Vec<usize> {
    let descriptor = sprite();
    (0..samples)
        .map(|index| clock.frame("hero", &descriptor, pose, start_ms + index * step_ms))
        .collect()
}

#[test]
fn mounted_stand_loops_every_source_frame_from_state_entry() {
    // Arrange
    let mut clock = PoseClock::default();

    // Act
    let frames = cycle(&mut clock, "骑站", 5_037, 160, 21);

    // Assert
    let expected = (0..21).map(|step| step % 10).collect::<Vec<_>>();
    assert_eq!(frames, expected);
}

#[test]
fn unmounted_stand_uses_the_body_default_clip_and_wraps() {
    // Arrange
    let mut clock = PoseClock::default();

    // Act
    let frames = cycle(&mut clock, "站立", 777, 120, 17);

    // Assert
    let expected = (0..17).map(|step| step % 8).collect::<Vec<_>>();
    assert_eq!(frames, expected);
}

#[test]
fn run_and_mounted_run_cycles_advance_over_time() {
    // Arrange
    let mut run_clock = PoseClock::default();
    let mut ride_clock = PoseClock::default();

    // Act
    let run = cycle(&mut run_clock, "跑步", 40, 90, 12);
    let ride = cycle(&mut ride_clock, "骑行", 40, 90, 12);

    // Assert
    let expected = (0..12).map(|step| step % 10).collect::<Vec<_>>();
    assert_eq!(run, expected);
    assert_eq!(ride, expected);
}

#[test]
fn entering_a_different_pose_restarts_at_frame_zero() {
    // Arrange
    let descriptor = sprite();
    let mut clock = PoseClock::default();
    clock.frame("hero", &descriptor, "骑行", 0);

    // Act
    let after_run = clock.frame("hero", &descriptor, "骑行", 450);
    let first_stand = clock.frame("hero", &descriptor, "骑站", 451);

    // Assert
    assert_eq!(after_run, 5);
    assert_eq!(first_stand, 0);
}

#[test]
fn stopping_while_mounted_selects_the_looping_mounted_stand() {
    // Arrange
    let input = idle(true, false);

    // Act
    let selected = local_action(input);

    // Assert
    assert_eq!(selected, ("骑站", PoseSource::Locomotion));
    assert!(is_looping_locomotion(selected.0));
}

#[test]
fn movement_replaces_a_held_spell_preparation_pose() {
    // Arrange
    let input = LocalPoseInput {
        preparation_action: Some("法术"),
        act: "法术",
        ..idle(false, true)
    };

    // Act
    let selected = local_action(input);

    // Assert
    assert_eq!(selected, ("跑步", PoseSource::Locomotion));
}

#[test]
fn movement_replaces_a_finishing_attack_clip_while_mounted() {
    // Arrange
    let input = LocalPoseInput {
        act: "攻01",
        ..idle(true, true)
    };

    // Act
    let selected = local_action(input);

    // Assert
    assert_eq!(selected, ("骑行", PoseSource::Locomotion));
}

#[test]
fn standing_cast_keeps_its_source_preparation_pose() {
    // Arrange
    let input = LocalPoseInput {
        preparation_action: Some("法术"),
        ..idle(false, false)
    };

    // Act
    let selected = local_action(input);

    // Assert
    assert_eq!(selected, ("法术", PoseSource::Preparation));
}

#[test]
fn death_outranks_movement() {
    // Arrange
    let input = LocalPoseInput {
        dead: true,
        ..idle(true, true)
    };

    // Act
    let selected = local_action(input);

    // Assert
    assert_eq!(selected.1, PoseSource::Death);
}

#[test]
fn cold_frame_prefers_the_previous_frame_not_frame_zero() {
    // Arrange
    let frames = (0..6).collect::<Vec<_>>();

    // Act
    let ordered = recent_first(frames, 3);

    // Assert
    assert_eq!(ordered, vec![2, 1, 0, 5, 4, 3]);
}
