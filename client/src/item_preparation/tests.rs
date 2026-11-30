use super::*;

#[test]
fn preparing_acceptance_starts_the_bar_with_the_item_name() {
    // Arrange
    let (kind, result) = (10, 1);

    // Act
    let feedback = feedback_from_action(kind, result, "item-use-preparing", "土地符");

    // Assert
    assert_eq!(
        feedback,
        Some(ItemPreparationFeedback::Preparing {
            item_name: "土地符".into()
        })
    );
}

#[test]
fn accepted_completion_lets_the_source_bar_run_out() {
    // Arrange
    let (kind, result) = (10, 1);

    // Act
    let feedback = feedback_from_action(kind, result, "", "土地符");

    // Assert
    assert_eq!(feedback, None);
}

#[test]
fn rejected_delayed_completion_stops_the_bar() {
    // Arrange
    let (kind, result) = (10, 2);

    // Act
    let feedback = feedback_from_action(kind, result, "item-use-selection-changed", "");

    // Assert
    assert_eq!(feedback, Some(ItemPreparationFeedback::Rejected));
}

#[test]
fn a_second_use_during_the_wait_keeps_the_bar() {
    // Arrange
    let (kind, result) = (10, 2);

    // Act
    let feedback = feedback_from_action(kind, result, "item-use-pending", "土地符");

    // Assert
    assert_eq!(feedback, None);
}

#[test]
fn other_action_kinds_are_ignored() {
    // Arrange
    let (kind, result) = (3, 1);

    // Act
    let feedback = feedback_from_action(kind, result, "item-use-preparing", "土地符");

    // Assert
    assert_eq!(feedback, None);
}

#[test]
fn only_server_item_preparation_cancellations_stop_the_item_bar() {
    // Arrange
    let active = ITEM_PREPARATION_CAST_ID;

    // Act
    let owned = owns_cancellation(active, "item-prepare/少侠/3");
    let skill = owns_cancellation(active, "cast-42");
    let prefix_only = owns_cancellation(active, "item-preparex/1");
    let not_item_bar = owns_cancellation("cast-42", "item-prepare/少侠/3");

    // Assert
    assert!(owned);
    assert!(!skill);
    assert!(!prefix_only);
    assert!(!not_item_bar);
}
