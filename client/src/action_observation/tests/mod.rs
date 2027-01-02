use super::{
    model::{History, CAPACITY},
    projection,
};
use xlqy_wire::ActionOutcome;
mod pose_transport;
mod transport;

fn report(history: &History, after: u32) -> serde_json::Value {
    serde_json::to_value(projection::report(history, after)).unwrap()
}

fn action(actor: &str) -> ActionOutcome {
    ActionOutcome {
        kind: 1,
        result: 3,
        actor_id: actor.into(),
        target_id: "enemy".into(),
        ability: String::new(),
        item_name: String::new(),
        quantity: 0,
        skill_id: String::new(),
        client_action_id: 0,
        target_x: 1,
        target_y: 2,
        direction: 0,
        target_life: 50,
        target_life_max: 100,
        critical: false,
        reason: String::new(),
    }
}

#[test]
fn action_observation_keeps_player_pet_and_summon_identity_and_order() {
    // Arrange
    let mut history = History::default();
    for actor in ["player", "pet", "summon"] {
        history.record(&action(actor));
    }
    // Act
    let result = report(&history, 1);
    // Assert
    assert_eq!(result["events"].as_array().unwrap().len(), 2);
    assert_eq!(result["events"][0]["actor_id"], "pet");
    assert_eq!(result["events"][1]["actor_id"], "summon");
    assert_eq!(result["events"][0]["seq"], 2);
    assert_eq!(result["events"][1]["target_life"], 50);
    assert_eq!(result["gap"], false);
}

#[test]
fn action_observation_bounds_memory_and_reports_lost_evidence() {
    // Arrange
    let mut history = History::default();
    for _ in 0..CAPACITY {
        history.record(&action("pet"));
    }
    // Act
    history.record(&action("summon"));
    // Assert
    assert_eq!(history.events.len(), CAPACITY);
    assert!(history.gap_after(0));
    assert!(!history.gap_after(1));
    assert!(history.gap_after(history.latest + 1));
    assert_eq!(
        report(&history, history.latest)["events"],
        serde_json::json!([])
    );
}

#[test]
fn action_observation_reconnect_invalidates_epoch_without_reusing_sequence() {
    // Arrange
    let mut history = History::default();
    history.record(&action("old-player"));
    // Act
    history.new_connection();
    // Assert
    assert_eq!(history.epoch, 1);
    assert!(history.events.is_empty());
    assert!(history.gap_after(0));
    assert_eq!(history.latest, 1);
    assert!(!history.gap_after(1));
}

#[test]
fn action_observation_sequence_exhaustion_fails_closed() {
    // Arrange
    let mut history = History {
        latest: u32::MAX,
        ..Default::default()
    };
    // Act
    history.record(&action("pet"));
    // Assert
    assert!(history.gap_after(u32::MAX));
    assert!(history.events.is_empty());
}

#[test]
fn action_observation_preserves_the_existing_local_action_report_shape() {
    // Arrange
    let mut input = action("player");
    input.ability = "ability".into();
    input.item_name = "item".into();
    input.quantity = 2;
    input.skill_id = "skill".into();
    input.reason = "reason".into();
    input.direction = 7;
    // Act
    let report = serde_json::to_value(projection::action_view(&input)).unwrap();
    // Assert: no actor filtering or wire naming change is hidden by this refactor.
    assert_eq!(
        report,
        serde_json::json!({
            "kind": "basic_attack", "kind_code": 1, "result": "hit", "result_code": 3,
            "actor_id": "player", "target_id": "enemy", "ability": "ability",
            "skill_id": "skill", "item_name": "item", "quantity": 2,
            "target_life": 50, "target_life_max": 100, "direction": 7, "reason": "reason",
        })
    );
}

#[test]
fn action_observation_preserves_all_action_and_result_names() {
    // Arrange
    let names = [
        "unspecified",
        "basic_attack",
        "skill",
        "interact",
        "pickup",
        "death",
        "teleport",
        "revive",
        "item_move",
        "item_split",
        "item_use",
        "item_discard",
        "equip",
        "unequip",
        "identify",
        "repair",
        "item_bind",
        "pet_rename",
        "item_lock",
        "vending",
        "pet_release",
        "unspecified",
    ];
    let results = [
        "unspecified",
        "accepted",
        "rejected",
        "hit",
        "miss",
        "killed",
        "unspecified",
    ];
    for (kind, name) in names.iter().enumerate() {
        for (result, result_name) in results.iter().enumerate() {
            let mut input = action("pet");
            input.kind = kind as u8;
            input.result = result as u8;
            // Act
            let value = serde_json::to_value(projection::action_view(&input)).unwrap();
            // Assert
            assert_eq!(value["kind"], *name);
            assert_eq!(value["result"], *result_name);
        }
    }
}
