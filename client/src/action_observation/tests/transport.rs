use super::super::{
    model::CAPACITY,
    transport::{capture, TransportHistory},
    transport_projection,
};
use xlqy_wire::S2cKind;

fn report(history: &TransportHistory, after: u32) -> serde_json::Value {
    serde_json::to_value(transport_projection::report(history, after)).unwrap()
}

fn changed(hp: i64) -> S2cKind {
    S2cKind::NpcChanged(xlqy_core::Entity {
        id: "enemy".into(),
        hp,
        hp_max: 100,
        state: 1,
        on_sale: true,
        sale_ad: "好货".into(),
        ..Default::default()
    })
}

#[test]
fn transport_evidence_preserves_healing_between_two_actor_hits() {
    // Arrange
    let mut history = TransportHistory::default();
    let inputs = [
        S2cKind::ActionResult(super::action("summon")),
        changed(83),
        S2cKind::ActionResult(super::action("pet")),
    ];
    for input in &inputs {
        history.record(&capture(input).unwrap());
    }
    // Act
    let result = report(&history, 0);
    // Assert
    let events = result["events"].as_array().unwrap();
    assert_eq!(events.len(), 3);
    assert_eq!(events[0]["actor_id"], "summon");
    assert_eq!(
        events[1],
        serde_json::json!({
            "seq": 2,
            "event": "npc_changed",
            "id": "enemy",
            "hp": 83,
            "hp_max": 100,
            "state": 1,
            "on_sale": true,
            "sale_ad": "好货"
        })
    );
    assert_eq!(events[2]["actor_id"], "pet");
    assert_eq!(events[2]["seq"], 3);
    assert_eq!(result["gap"], false);
}

#[test]
fn transport_evidence_preserves_health_death_despawn_and_resync_boundaries() {
    // Arrange
    let mut history = TransportHistory::default();
    for event in [
        S2cKind::NpcUpdate {
            id: "enemy".into(),
            hp: 40,
        },
        S2cKind::NpcDied {
            id: "enemy".into(),
            life_before_death: 0,
        },
        S2cKind::NpcDespawned("enemy".into()),
        S2cKind::NpcVisibility(Vec::new()),
        S2cKind::EnterMap {
            map_id: "other".into(),
            x: 1,
            y: 2,
            direction: None,
            entities: Vec::new(),
            portals: Vec::new(),
            pk_mode: 1,
        },
        S2cKind::World(Box::default()),
    ] {
        history.record(&capture(&event).unwrap());
    }
    // Act
    let result = report(&history, 0);
    // Assert
    assert_eq!(result["events"][0]["event"], "npc_health");
    assert_eq!(result["events"][0]["hp"], 40);
    assert_eq!(result["events"][1]["event"], "npc_died");
    assert_eq!(result["events"][2]["event"], "npc_despawned");
    assert_eq!(result["events"][3]["reason"], "npc_visibility");
    assert_eq!(result["events"][4]["reason"], "enter_map");
    assert_eq!(result["events"][5]["reason"], "world");
}

#[test]
fn transport_evidence_ignores_heartbeats_without_allocating_world_copies() {
    // Arrange
    let message = S2cKind::Heartbeat {
        server_time_ms: 1,
        sequence: 2,
        session_revision: 3,
    };
    // Act
    let event = capture(&message);
    // Assert
    assert!(event.is_none());
}

#[test]
fn transport_evidence_records_the_typed_shop_identity_and_item_count() {
    // Arrange.
    let message = S2cKind::ShopList(xlqy_core::ShopSnap {
        shop_id: "normal/杭州城/菜店".into(),
        items: vec![Default::default(), Default::default()],
        ..Default::default()
    });
    let mut history = TransportHistory::default();
    history.record(&capture(&message).unwrap());

    // Act.
    let result = report(&history, 0);

    // Assert.
    assert_eq!(
        result["events"][0],
        serde_json::json!({
            "seq": 1,
            "event": "shop_list",
            "shop_id": "normal/杭州城/菜店",
            "item_count": 2
        })
    );
}

#[test]
fn transport_evidence_never_clamps_malformed_health_into_valid_proof() {
    // Arrange
    let mut history = TransportHistory::default();
    history.record(&capture(&changed(-1)).unwrap());
    // Act
    let result = report(&history, 0);
    // Assert
    assert_eq!(result["events"][0]["hp"], -1);
}

#[test]
fn transport_evidence_bounds_memory_and_fails_closed_on_lost_sequences() {
    // Arrange
    let mut history = TransportHistory::default();
    let event = capture(&changed(83)).unwrap();
    for _ in 0..CAPACITY {
        history.record(&event);
    }
    // Act
    history.record(&event);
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
fn transport_reconnect_keeps_monotonic_sequence_and_invalidates_epoch() {
    // Arrange
    let mut history = TransportHistory::default();
    history.record(&capture(&changed(83)).unwrap());
    // Act
    history.new_connection();
    // Assert
    assert_eq!(history.epoch, 1);
    assert_eq!(history.latest, 1);
    assert!(history.events.is_empty());
    assert!(history.gap_after(0));
}

#[test]
fn transport_sequence_and_epoch_exhaustion_are_not_silent_resets() {
    // Arrange
    let mut history = TransportHistory {
        latest: u32::MAX,
        epoch: u32::MAX,
        ..Default::default()
    };
    // Act
    history.record(&capture(&changed(83)).unwrap());
    history.new_connection();
    // Assert
    assert!(history.exhausted);
    assert!(history.gap_after(u32::MAX));
    assert!(history.events.is_empty());
}
