use super::super::{
    transport::{applied_pose, capture, TransportHistory},
    transport_projection,
};
use xlqy_core::{ActorMotionStopped, ActorRunReaffirmed, Entity, MotionStopReason, WorldSnapshot};
use xlqy_wire::S2cKind;

#[test]
fn assistant_transport_evidence_keeps_snapshot_clock_and_exact_checkbox_edges() {
    // Arrange
    let snapshot = xlqy_wire::AssistantServerState {
        run_id: 7,
        runtime_revision: 3,
        config_revision: 1,
        started_at_server_ms: Some(1_000),
        phase: 12,
        run_checkbox_checked: true,
        reason: 0,
        target_entity_id: String::new(),
        current_skill_id: String::new(),
        config_version: 0,
        validated_config: None,
        statistics: None,
    };
    let mut changed = snapshot.clone();
    changed.runtime_revision = 4;
    changed.run_checkbox_checked = false;
    changed.started_at_server_ms = None;
    let mut history = TransportHistory::default();

    // Act
    history.record(&capture(&S2cKind::AssistantSnapshot(snapshot)).unwrap());
    history.record(&capture(&S2cKind::AssistantStateChanged(changed)).unwrap());
    let report = serde_json::to_value(transport_projection::report(&history, 0)).unwrap();

    // Assert
    let events = report["events"].as_array().unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["event"], "assistant_state");
    assert_eq!(events[0]["source"], "snapshot");
    assert_eq!(events[0]["started_at_server_ms"], 1_000);
    assert_eq!(events[0]["run_checkbox_checked"], true);
    assert_eq!(events[1]["source"], "state_changed");
    assert_eq!(events[1]["started_at_server_ms"], serde_json::Value::Null);
    assert_eq!(events[1]["run_id"], 7);
    assert_eq!(events[1]["runtime_revision"], 4);
    assert_eq!(events[1]["run_checkbox_checked"], false);
    assert_eq!(report["gap"], false);
}

#[test]
fn transport_evidence_tracks_pose_and_motion_without_guessing_from_phase() {
    // Arrange: retain exact incoming order, including a stop after a Sit packet.
    let id = "entity/player/本人";
    let messages = [
        S2cKind::PlayerStand {
            id: id.into(),
            x: 10,
            y: 20,
            direction: 3,
            appearance_action: 20,
            contact_name: String::new(),
        },
        S2cKind::PlayerSit { id: id.into() },
        S2cKind::ActorMotionStopped(ActorMotionStopped {
            movement_id: 7,
            actor_id: id.into(),
            map_id: "试炼幻境".into(),
            server_time_ms: 1000,
            x: 10,
            y: 20,
            direction: 3,
            reason: MotionStopReason::Replanned,
        }),
    ];
    let mut history = TransportHistory::default();
    // Act
    for message in &messages {
        history.record(&capture(message).expect("pose/motion wire evidence must not be dropped"));
    }
    let report = serde_json::to_value(transport_projection::report(&history, 0)).unwrap();
    // Assert
    let events = report["events"].as_array().unwrap();
    assert_eq!(events.len(), 3);
    assert_eq!(events[0]["pose"], "stand");
    assert_eq!(events[0]["appearance_action"], 20);
    assert!(events[0]["raw_dest"].is_null());
    assert!(events[0]["speed"].is_null());
    assert_eq!(events[1]["pose"], "sit");
    assert_eq!(events[1]["appearance_action"], 0);
    assert!(events[1]["raw_dest"].is_null());
    assert!(events[1]["speed"].is_null());
    assert_eq!(events[2]["event"], "motion_stopped");
    assert_eq!(events[2]["movement_id"], 7);
    assert_eq!(events[2]["id"], id);
    assert_eq!(events[2]["reason"], "replanned");
    assert_eq!(events[2]["position"], serde_json::json!([10, 20]));
    assert_eq!(events[2]["map_id"], "试炼幻境");
}

#[test]
fn applied_pose_evidence_distinguishes_decode_from_world_reducer_state() {
    // Arrange
    let id = "entity/player/同伴";
    let mut world = WorldSnapshot {
        entities: vec![Entity {
            id: id.into(),
            kind: "player".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let message = S2cKind::PlayerStand {
        id: id.into(),
        x: 10,
        y: 20,
        direction: 3,
        appearance_action: 24,
        contact_name: String::new(),
    };
    let mut history = TransportHistory::default();

    // Act
    xlqy_wire::apply_s2c_to_world(&mut world, &message);
    history.record(&applied_pose(&message, Some(&world)).expect("pose application evidence"));
    let report = serde_json::to_value(transport_projection::report(&history, 0)).unwrap();

    // Assert
    let event = &report["events"][0];
    assert_eq!(event["event"], "pose_applied");
    assert_eq!(event["id"], id);
    assert_eq!(event["entity_found"], true);
    assert_eq!(event["appearance_action"], 24);
}

#[test]
fn motion_evidence_retains_source_endpoint_not_only_movement_id() {
    // Arrange: source paths may finish at a cell centre, not the raw target.
    let message = S2cKind::ActorMotionPlan(xlqy_core::ActorMotionPlan {
        movement_id: 20,
        actor_id: "entity/player/本人".into(),
        map_id: "试炼幻境".into(),
        server_started_at_ms: 1000,
        from_x: 6368,
        from_y: 7184,
        waypoints: vec![(6432, 7184), (6432, 7216)],
        speed: 4,
        direction: 2,
        mounted: false,
        source: xlqy_core::MotionPlanSource::Assistant,
        run_id: 1,
        assistant_runtime_revision: 1,
        requested_destination: Some((6460, 7220)),
    });
    let mut history = TransportHistory::default();
    // Act
    history.record(&capture(&message).unwrap());
    let report = serde_json::to_value(transport_projection::report(&history, 0)).unwrap();
    // Assert: retain bounded geometry; do not duplicate every path node.
    let event = &report["events"][0];
    assert_eq!(event["map_id"], "试炼幻境");
    assert_eq!(event["from"], serde_json::json!([6368, 7184]));
    assert_eq!(event["endpoint"], serde_json::json!([6432, 7216]));
    assert_eq!(event["raw_dest"], serde_json::json!([6460, 7220]));
    assert_eq!(event["waypoint_count"], 2);
    assert_eq!(event["speed"], 4);
    assert!(event.get("waypoints").is_none());
}

#[test]
fn received_reaffirm_packets_keep_raw_destinations_in_transport_history() {
    // Arrange: map broadcast and same-map team relay may deliver the same
    // packet twice; transport history reports both, independently of the
    // motion reducer's idempotent decision.
    let packet = S2cKind::ActorRunReaffirmed(ActorRunReaffirmed {
        movement_id: 20,
        reaffirm_seq: 3,
        actor_id: "entity/player/同伴".into(),
        map_id: "试炼幻境".into(),
        server_time_ms: 2_000,
        x: 96,
        y: 16,
        dest_x: 416,
        dest_y: 16,
        speed: 4,
        run_id: 7,
        assistant_runtime_revision: 1,
    });
    let mut history = TransportHistory::default();

    // Act
    history.record(&capture(&packet).expect("first reaffirm wire evidence"));
    history.record(&capture(&packet).expect("team relay wire evidence"));
    let report = serde_json::to_value(transport_projection::report(&history, 0)).unwrap();

    // Assert: `seq` is the observation order; `reaffirm_seq` is the source
    // packet sequence used for client deduplication.
    let events = report["events"].as_array().unwrap();
    assert_eq!(events.len(), 2);
    for (index, event) in events.iter().enumerate() {
        assert_eq!(event["event"], "motion_reaffirmed");
        assert_eq!(event["seq"], (index + 1) as u32);
        assert_eq!(event["id"], "entity/player/同伴");
        assert_eq!(event["map_id"], "试炼幻境");
        assert_eq!(event["movement_id"], 20);
        assert_eq!(event["reaffirm_seq"], 3);
        assert_eq!(event["speed"], 4);
        assert_eq!(event["position"], serde_json::json!([96, 16]));
        assert_eq!(event["raw_dest"], serde_json::json!([416, 16]));
        assert_eq!(event["server_time_ms"], 2_000);
        assert!(event.get("waypoints").is_none());
    }
}

#[test]
fn legacy_peer_run_history_exposes_raw_target_and_speed_without_a_route() {
    // Arrange
    let packet = S2cKind::PlayerRun {
        id: "entity/player/同伴".into(),
        x: 96,
        y: 16,
        dest_x: 416,
        dest_y: 48,
        speed: 4,
    };
    let mut history = TransportHistory::default();

    // Act
    history.record(&capture(&packet).expect("legacy Run wire evidence"));
    let report = serde_json::to_value(transport_projection::report(&history, 0)).unwrap();

    // Assert
    let event = &report["events"][0];
    assert_eq!(event["event"], "pose");
    assert_eq!(event["pose"], "run");
    assert_eq!(event["raw_dest"], serde_json::json!([416, 48]));
    assert_eq!(event["speed"], 4);
    assert!(event.get("waypoints").is_none());
    assert!(event.get("movement_id").is_none());
}
