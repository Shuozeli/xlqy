use glam::Vec2;

use super::standing;
use crate::cast::{decide, stop_at_next_point, QuickSkillPress, QuickSkillState};

#[test]
fn a_standing_press_casts_and_predicts() {
    // Arrange
    let state = QuickSkillState::of(&standing(Vec2::new(10.0, 10.0)), false, false, false);

    // Act
    let press = decide(state);

    // Assert
    assert_eq!(press, QuickSkillPress::Cast { predict: true });
}

#[test]
fn a_running_press_stops_then_casts() {
    // Arrange
    let mut walker = standing(Vec2::new(10.0, 10.0));
    walker.run_active = true;

    // Act
    let press = decide(QuickSkillState::of(&walker, false, false, false));

    // Assert
    assert_eq!(press, QuickSkillPress::StopThenCast);
}

#[test]
fn a_press_while_casting_or_jumping_is_ignored() {
    // Arrange
    let casting = QuickSkillState::of(&standing(Vec2::ZERO), false, false, true);
    let jumping = QuickSkillState {
        jumping: true,
        ..Default::default()
    };

    // Act
    let presses = (decide(casting), decide(jumping));

    // Assert
    assert_eq!(
        presses,
        (QuickSkillPress::Ignored, QuickSkillPress::Ignored)
    );
}

#[test]
fn a_mounted_or_cooling_press_is_sent_without_prediction() {
    // Arrange
    let mounted = QuickSkillState::of(&standing(Vec2::ZERO), true, false, false);
    let cooling = QuickSkillState::of(&standing(Vec2::ZERO), false, true, false);

    // Act
    let presses = (decide(mounted), decide(cooling));

    // Assert
    let sent = QuickSkillPress::Cast { predict: false };
    assert_eq!(presses, (sent, sent));
}

#[test]
fn stopping_keeps_the_current_point_as_the_last_one() {
    // Arrange
    let mut walker = standing(Vec2::new(10.0, 10.0));
    walker.run_active = true;
    walker.target = Some(Vec2::new(74.0, 10.0));
    walker.waypoints = vec![Vec2::new(138.0, 10.0), Vec2::new(202.0, 10.0)];
    walker.pending = Some(("attack".into(), "m".into(), 0));

    // Act
    stop_at_next_point(&mut walker);

    // Assert
    assert_eq!(walker.target, Some(Vec2::new(74.0, 10.0)));
    assert!(walker.waypoints.is_empty() && walker.pending.is_none());
}
