use super::*;

fn skill_bar() -> crate::preparation_lifecycle::CastPreparation {
    crate::preparation_lifecycle::CastPreparation {
        active: Some(crate::preparation_lifecycle::ActiveCastPreparation {
            cast_id: "cast-42".into(),
            skill_id: "道家/符术/001".into(),
            skill_name: "符术".into(),
            actor_action: "法术".into(),
            started_at_ms: 1_000,
            duration_ms: 2_000,
        }),
        ..Default::default()
    }
}

fn preparing(name: &str) -> ItemPreparationFeedback {
    ItemPreparationFeedback::Preparing {
        item_name: name.into(),
    }
}

#[test]
fn item_preparation_shows_the_four_second_standing_bar() {
    // Arrange
    let mut preparation = crate::preparation_lifecycle::CastPreparation::default();

    // Act
    apply(&mut preparation, [preparing("土地符")], 5_000);

    // Assert
    let active = preparation.active.expect("item bar");
    assert_eq!(active.cast_id, ITEM_PREPARATION_CAST_ID);
    assert_eq!(active.skill_name, "土地符");
    assert_eq!(active.actor_action, "");
    assert_eq!((active.started_at_ms, active.duration_ms), (5_000, 4_000));
}

#[test]
fn the_item_bar_hides_when_the_source_delay_runs_out() {
    // Arrange
    let mut preparation = crate::preparation_lifecycle::CastPreparation::default();
    apply(&mut preparation, [preparing("土地符")], 5_000);

    // Act
    apply(&mut preparation, [], 9_000);

    // Assert
    assert!(preparation.active.is_none());
}

#[test]
fn the_item_bar_stays_visible_before_the_delay_ends() {
    // Arrange
    let mut preparation = crate::preparation_lifecycle::CastPreparation::default();
    apply(&mut preparation, [preparing("土地符")], 5_000);

    // Act
    apply(&mut preparation, [], 8_999);

    // Assert
    assert!(preparation.active.is_some());
}

#[test]
fn a_rejection_does_not_clear_a_skill_bar() {
    // Arrange
    let mut preparation = skill_bar();

    // Act
    apply(&mut preparation, [ItemPreparationFeedback::Rejected], 1_500);

    // Assert
    assert_eq!(preparation.active.unwrap().cast_id, "cast-42");
}

#[test]
fn the_timeout_never_retires_a_skill_bar() {
    // Arrange
    let mut preparation = skill_bar();

    // Act
    apply(&mut preparation, [], 60_000);

    // Assert
    assert!(preparation.active.is_some());
}
