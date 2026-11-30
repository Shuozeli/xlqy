use super::MotionVersions;

#[test]
fn late_stop_cannot_terminate_a_newer_plan() {
    // Arrange
    let mut versions = MotionVersions::default();
    assert!(versions.accept_plan("pet", 2));
    // Act
    let stale = versions.accept_stop("pet", 1);
    // Assert
    assert!(!stale);
    assert!(versions.accept_stop("pet", 2));
}

#[test]
fn stopped_plan_cannot_be_replayed_and_other_actor_is_independent() {
    // Arrange
    let mut versions = MotionVersions::default();
    assert!(versions.accept_stop("pet", 2));
    // Act
    let replayed = versions.accept_plan("pet", 2);
    // Assert
    assert!(!replayed);
    assert!(!versions.accept_stop("pet", 2));
    assert!(versions.accept_plan("other", 1));
    assert!(versions.accept_plan("pet", 3));
}

#[test]
fn reset_and_departure_drop_old_session_metadata() {
    // Arrange
    let mut versions = MotionVersions::default();
    versions.accept_plan("pet", 3);
    versions.accept_plan("other", 4);
    // Act
    versions.retain_actors(&["pet"]);
    // Assert
    assert!(versions.accept_plan("other", 1));
    assert!(!versions.accept_plan("pet", 1));
    versions.clear();
    assert!(versions.accept_plan("pet", 1));
}

#[test]
fn invalid_identity_or_zero_id_is_rejected_without_recording_it() {
    // Arrange
    let mut versions = MotionVersions::default();
    // Act
    let results = [
        versions.accept_plan("", 1),
        versions.accept_plan("pet", 0),
        versions.accept_stop("", 1),
        versions.accept_stop("pet", 0),
    ];
    // Assert
    assert_eq!(results, [false; 4]);
    assert_eq!(versions, MotionVersions::default());
}

#[test]
fn reaffirmations_dedupe_within_one_live_plan_without_advancing_the_plan_id() {
    // Arrange
    let mut versions = MotionVersions::default();
    assert!(versions.accept_plan("actor", 7));

    // Act
    let first = versions.accept_reaffirm("actor", 7, 1);
    let duplicate = versions.accept_reaffirm("actor", 7, 1);
    let second = versions.accept_reaffirm("actor", 7, 2);
    let stale = versions.accept_reaffirm("actor", 7, 1);

    // Assert
    assert!((first, duplicate, second, stale) == (true, false, true, false));
    assert!(!versions.accept_plan("actor", 7));
    assert!(versions.accept_stop("actor", 7));
    assert!(!versions.accept_reaffirm("actor", 7, 3));
    assert!(versions.accept_plan("actor", 8));
    assert!(versions.accept_reaffirm("actor", 8, 1));
}
