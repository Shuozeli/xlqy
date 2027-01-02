use super::local_prediction::*;
use super::pending_action::PendingActorAction;

const LOCAL: &str = "entity/player/少侠";
const TARGET: &str = "entity/enemy/1";

fn outcome(actor_id: &str, result: u8, ability: &str) -> xlqy_wire::ActionOutcome {
    xlqy_wire::ActionOutcome {
        kind: 1,
        result,
        actor_id: actor_id.into(),
        target_id: TARGET.into(),
        ability: ability.into(),
        item_name: String::new(),
        quantity: 0,
        skill_id: String::new(),
        client_action_id: 0,
        target_x: 0,
        target_y: 0,
        direction: 3,
        target_life: 1,
        target_life_max: 1,
        critical: false,
        reason: String::new(),
    }
}

#[test]
fn accepted_outcome_confirms_a_predicted_swing_without_restarting_it() {
    // Arrange
    let mut swing = None;
    start_predicted_swing(&mut swing, TARGET);

    // Act
    let pose = reconcile_swing(&mut swing, LOCAL, &outcome(LOCAL, 1, "攻02"));

    // Assert
    assert_eq!(pose, None);
    assert_eq!(
        swing,
        Some(LocalSwing {
            target_id: TARGET.into(),
            awaiting_server: false,
            hit_shown: false,
        })
    );
}

#[test]
fn rejected_outcome_cancels_the_predicted_swing() {
    // Arrange
    let mut swing = None;
    start_predicted_swing(&mut swing, TARGET);

    // Act
    let pose = reconcile_swing(&mut swing, LOCAL, &outcome(LOCAL, 2, "攻01"));

    // Assert
    assert_eq!(
        pose,
        Some(PendingActorAction {
            action: String::new(),
            direction: None,
        })
    );
    assert_eq!(swing, None);
}

#[test]
fn rejected_outcome_without_a_prediction_changes_nothing() {
    // Arrange
    let mut swing = None;

    // Act
    let pose = reconcile_swing(&mut swing, LOCAL, &outcome(LOCAL, 2, "攻01"));

    // Assert
    assert_eq!(pose, None);
}

#[test]
fn server_repeated_swing_starts_the_server_clip_and_tracks_its_target() {
    // Arrange
    let mut swing = Some(LocalSwing {
        target_id: TARGET.into(),
        awaiting_server: false,
        hit_shown: true,
    });

    // Act
    let pose = reconcile_swing(&mut swing, LOCAL, &outcome(LOCAL, 1, "攻01"));

    // Assert
    assert_eq!(
        pose,
        Some(PendingActorAction {
            action: "攻01".into(),
            direction: Some(3),
        })
    );
    assert!(swing.is_some_and(|swing| !swing.hit_shown && !swing.awaiting_server));
}

#[test]
fn peer_outcome_leaves_the_local_swing_alone() {
    // Arrange
    let mut swing = None;
    start_predicted_swing(&mut swing, TARGET);
    let before = swing.clone();

    // Act
    let pose = reconcile_swing(&mut swing, LOCAL, &outcome("entity/player/同伴", 2, "攻01"));

    // Assert
    assert_eq!(pose, None);
    assert_eq!(swing, before);
}
