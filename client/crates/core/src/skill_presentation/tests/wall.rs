//! MOVE_REGION_WALL_DELAY (27): nine looping firewall pieces.

use super::*;

fn wall() -> SkillVisualDeclaration {
    SkillVisualDeclaration {
        cast: None,
        fly: None,
        explode: clip(10),
        ..source_move(27, true)
    }
}

fn pulse(phase: u16) -> SkillPresentation {
    SkillPresentation {
        geometry_phase: phase,
        ..event(SkillPresentationKind::Retired)
    }
}

#[test]
fn first_pulse_lights_a_piece_that_loops_for_the_source_wall_life() {
    // Arrange
    let mut machine = SkillVfxMachine::default();

    // Act
    machine.apply(&pulse(3), &wall(), 1_000);

    // Assert
    let visual = &machine.active()[0];
    assert_eq!(visual.stage, SkillVisualStage::Explode);
    assert_eq!(visual.playback, SkillVisualPlayback::LoopUntilExpired);
    assert_eq!(visual.duration_ms, 3_040);
}

#[test]
fn later_damage_pulses_do_not_stack_another_explosion_on_the_piece() {
    // Arrange
    let mut machine = SkillVfxMachine::default();
    machine.apply(&pulse(3), &wall(), 1_000);

    // Act: pulse 1 of piece 3 is phase 12.
    machine.apply(&pulse(12), &wall(), 1_520);

    // Assert
    assert_eq!(machine.active().len(), 1);
    assert_eq!(machine.active()[0].geometry_phase, 3);
    assert_eq!(machine.active()[0].started_at_ms, 1_000);
}

#[test]
fn each_of_the_nine_pieces_gets_its_own_image() {
    // Arrange
    let mut machine = SkillVfxMachine::default();

    // Act
    for piece in 0..9 {
        machine.apply(&pulse(piece), &wall(), 1_000);
    }

    // Assert
    assert_eq!(machine.active().len(), 9);
}

#[test]
fn overlapping_wall_piece_from_a_new_cast_replaces_the_older_piece_like_free_wall() {
    let mut machine = SkillVfxMachine::default();
    let first = SkillPresentation {
        cast_id: "wall-1".into(),
        retire_x: 320,
        retire_y: 240,
        ..pulse(0)
    };
    let overlapping = SkillPresentation {
        cast_id: "wall-2".into(),
        retire_x: 324,
        retire_y: 236,
        ..pulse(0)
    };
    let distant = SkillPresentation {
        cast_id: "wall-3".into(),
        retire_x: 400,
        retire_y: 240,
        ..pulse(0)
    };

    machine.apply(&first, &wall(), 1_000);
    machine.apply(&overlapping, &wall(), 2_000);
    machine.apply(&distant, &wall(), 2_100);

    assert_eq!(machine.active().len(), 2);
    assert!(machine.active().iter().all(|v| v.cast_id != "wall-1"));
    assert!(machine.active().iter().any(|v| v.cast_id == "wall-2"));
    assert!(machine.active().iter().any(|v| v.cast_id == "wall-3"));
}
