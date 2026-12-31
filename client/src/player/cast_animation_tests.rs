use super::*;

#[test]
fn predicted_cast_opens_on_input_and_preparing_does_not_restart_it() {
    // Arrange
    let mut animation = SourceCastAnimation::default();
    animation.predict(1_000);

    // Act
    animation.prepare("cast-1", 1_300);

    // Assert
    assert_eq!(animation.frame(1_300, 10, 100).unwrap().frame, 3);
}

#[test]
fn predicted_instant_cast_plays_full_sequence_without_skipping_opening_frames() {
    // Arrange: predict at 1000ms, instant release arrives at 1400ms (frame 4).
    let mut animation = SourceCastAnimation::default();
    animation.predict(1_000);
    assert_eq!(animation.frame(1_200, 10, 100).unwrap().frame, 2);

    // Act
    animation.release("cast-2", 1_400);

    // Assert: continues smoothly 4 -> 5 -> 6 -> 7 -> 8 -> 9 -> None (never teleports to 7).
    assert_eq!(animation.frame(1_400, 10, 100).unwrap().frame, 4);
    assert_eq!(animation.frame(1_600, 10, 100).unwrap().frame, 6);
    assert_eq!(animation.frame(1_700, 10, 100).unwrap().frame, 7);
    assert_eq!(animation.frame(1_900, 10, 100).unwrap().frame, 9);
    assert_eq!(animation.frame(2_000, 10, 100), None);
}

#[test]
fn rejected_or_unanswered_prediction_returns_to_stand() {
    // Arrange
    let mut rejected = SourceCastAnimation::default();
    rejected.predict(1_000);
    let mut unanswered = SourceCastAnimation::default();
    unanswered.predict(1_000);

    // Act
    rejected.cancel_prediction();
    let late = unanswered.frame(1_000 + PREDICTION_TIMEOUT_MS, 10, 100);

    // Assert
    assert_eq!(rejected.frame(1_100, 10, 100), None);
    assert_eq!(late, None);
}

#[test]
fn prediction_never_replaces_a_server_cast() {
    // Arrange
    let mut animation = SourceCastAnimation::default();
    animation.prepare("cast-1", 1_000);

    // Act
    animation.predict(1_500);
    animation.cancel_prediction();

    // Assert
    assert_eq!(animation.frame(1_500, 10, 100).unwrap().frame, 5);
}

#[test]
fn delayed_cast_advances_holds_releases_tail_once_then_stands() {
    let mut animation = SourceCastAnimation::default();
    animation.prepare("cast-1", 1_000);

    assert_eq!(animation.frame(1_000, 10, 100).unwrap().frame, 0);
    assert_eq!(animation.frame(1_500, 10, 100).unwrap().frame, 5);
    assert_eq!(
        animation.frame(1_600, 10, 100),
        Some(CastAnimationFrame {
            frame: 6,
            fallback_frame: Some(5),
            phase: "preparing-hold"
        })
    );
    assert_eq!(animation.frame(4_000, 10, 100).unwrap().frame, 6);

    animation.release("cast-1", 4_000);
    assert_eq!(animation.frame(4_000, 10, 100).unwrap().frame, 7);
    assert_eq!(animation.frame(4_100, 10, 100).unwrap().frame, 8);
    assert_eq!(animation.frame(4_200, 10, 100).unwrap().frame, 9);
    assert_eq!(animation.frame(4_300, 10, 100), None);
    assert_eq!(animation.frame(4_400, 10, 100), None);
}

#[test]
fn repeated_release_does_not_restart_multi_object_cast_tail() {
    let mut animation = SourceCastAnimation::default();
    animation.prepare("cast-1", 0);
    animation.release("cast-1", 1_000);
    animation.release("cast-1", 1_150);
    assert_eq!(animation.frame(1_200, 10, 100).unwrap().frame, 9);
}

#[test]
fn immediate_cast_plays_complete_opening_and_tail_from_frame_zero() {
    let mut animation = SourceCastAnimation::default();
    animation.release("cast-1", 1_000);

    assert_eq!(
        animation.frame(1_000, 10, 100),
        Some(CastAnimationFrame {
            frame: 0,
            fallback_frame: None,
            phase: "preparing-open",
        })
    );
    assert_eq!(
        animation.frame(1_700, 10, 100),
        Some(CastAnimationFrame {
            frame: 7,
            fallback_frame: Some(6),
            phase: "release-tail",
        })
    );
    assert_eq!(animation.frame(2_000, 10, 100), None);
}

#[test]
fn cancellation_only_clears_the_matching_cast() {
    let mut animation = SourceCastAnimation::default();
    animation.prepare("new", 0);
    animation.cancel("stale");
    assert!(animation.frame(500, 10, 100).is_some());
    animation.cancel("new");
    assert!(animation.frame(500, 10, 100).is_none());
}

#[test]
fn warrior_ultimate_skills_map_to_source_great_action_clips() {
    assert_eq!(crate::player::warrior_ultimate_action("释家/禅宗/008"), Some("ultimate-01"));
    assert_eq!(crate::player::warrior_ultimate_action("释家/武道/008"), Some("ultimate-02"));
    assert_eq!(crate::player::warrior_ultimate_action("释家/禅宗/001"), Some("ultimate-03"));
    assert_eq!(crate::player::warrior_ultimate_action("释家/武道/001"), Some("ultimate-04"));
    assert_eq!(crate::player::warrior_ultimate_action("释家/武道/005"), Some("ultimate-05"));
    assert_eq!(crate::player::warrior_ultimate_action("释家/密宗/001"), Some("ultimate-06"));
    assert_eq!(crate::player::warrior_ultimate_action("释家/密宗/006"), Some("ultimate-07"));
    assert_eq!(crate::player::warrior_ultimate_action("儒家/冰系/001"), None);

    let mut animation = SourceCastAnimation::default();
    animation.predict_action(Some("ultimate-03"), 1_000);
    assert_eq!(animation.action_name(), Some("ultimate-03"));
    animation.release_action("cast-ult", Some("ultimate-03"), 1_050);
    assert_eq!(animation.action_name(), Some("ultimate-03"));
    // ultimate-03 has 12 frames at 80ms/frame (960ms total).
    assert_eq!(animation.frame(1_050, 12, 80).unwrap().frame, 0);
    assert_eq!(animation.frame(1_880, 12, 80).unwrap().frame, 11);
    assert_eq!(animation.frame(1_960, 12, 80), None);
}
