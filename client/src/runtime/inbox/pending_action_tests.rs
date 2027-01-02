use super::pending_action::*;

#[test]
fn accepted_basic_attack_keeps_the_server_authored_facing() {
    // Arrange
    let mut world = xlqy_core::WorldSnapshot::default();
    world.char.name = "少侠".into();
    let outcome = xlqy_wire::ActionOutcome {
        kind: 1,
        result: 1,
        actor_id: "entity/player/少侠".into(),
        ability: "攻02".into(),
        direction: 6,
        target_id: "entity/enemy/1".into(),
        item_name: String::new(),
        quantity: 0,
        skill_id: String::new(),
        client_action_id: 0,
        target_x: 0,
        target_y: 0,
        target_life: 1,
        target_life_max: 1,
        critical: false,
        reason: String::new(),
    };

    // Act
    let pending = accepted_local_basic_attack_action(&world, &outcome);

    // Assert
    assert_eq!(
        pending,
        Some(PendingActorAction {
            action: "攻02".into(),
            direction: Some(6),
        })
    );
}

#[test]
fn accepted_expression_keeps_source_identity_and_facing() {
    // Arrange
    let mut world = xlqy_core::WorldSnapshot::default();
    world.char.name = "少侠".into();
    let outcome = xlqy_wire::ActionOutcome {
        kind: 3,
        result: 1,
        actor_id: "entity/player/少侠".into(),
        ability: "吹笛子".into(),
        direction: 5,
        target_id: String::new(),
        item_name: String::new(),
        quantity: 0,
        skill_id: String::new(),
        client_action_id: 0,
        target_x: 0,
        target_y: 0,
        target_life: 0,
        target_life_max: 0,
        critical: false,
        reason: String::new(),
    };

    // Act
    let pending = accepted_local_appearance_action(&world, &outcome);

    // Assert
    assert_eq!(
        pending,
        Some(PendingActorAction {
            action: "吹笛子".into(),
            direction: Some(5),
        })
    );
}
