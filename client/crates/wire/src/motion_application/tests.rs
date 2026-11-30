use crate::{apply_s2c_to_world, S2cKind};
use xlqy_core::{
    ActorMotionPlan, ActorMotionStopped, ActorRunReaffirmed, Entity, MotionPlanSource,
    MotionStopReason, WorldSnapshot,
};

fn scene() -> (WorldSnapshot, ActorMotionPlan, ActorMotionStopped) {
    let mut world = WorldSnapshot::default();
    world.char.map = "map".into();
    world.char.name = "hero".into();
    world.entities.push(Entity {
        id: "pet".into(),
        kind: "pet".into(),
        x: 20,
        y: 30,
        state: 2,
        ..Default::default()
    });
    let plan = ActorMotionPlan {
        movement_id: 2,
        actor_id: "pet".into(),
        map_id: "map".into(),
        server_started_at_ms: 1000,
        from_x: 20,
        from_y: 30,
        waypoints: vec![(100, 100)],
        speed: 4,
        direction: 7,
        mounted: false,
        source: MotionPlanSource::Scripted,
        run_id: 0,
        assistant_runtime_revision: 0,
        requested_destination: None,
    };
    let stop = ActorMotionStopped {
        movement_id: 1,
        actor_id: "pet".into(),
        map_id: "map".into(),
        server_time_ms: 1500,
        x: 100,
        y: 100,
        direction: 0,
        reason: MotionStopReason::Arrived,
    };
    (world, plan, stop)
}

#[test]
fn stale_stop_is_rejected_before_mutating_any_authoritative_entity_fields() {
    // Arrange
    let (mut world, plan, stop) = scene();
    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::ActorMotionPlan(plan)
    ));
    let before = world.clone();
    // Act
    let accepted = apply_s2c_to_world(&mut world, &S2cKind::ActorMotionStopped(stop));
    // Assert
    assert!(!accepted);
    assert_eq!(world, before);
}

#[test]
fn current_stop_updates_once_and_prevents_late_plan_replay() {
    // Arrange
    let (mut world, plan, mut stop) = scene();
    stop.movement_id = 2;
    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::ActorMotionPlan(plan.clone())
    ));
    // Act
    let accepted = apply_s2c_to_world(&mut world, &S2cKind::ActorMotionStopped(stop.clone()));
    // Assert
    assert!(accepted);
    assert_eq!(
        (
            world.entities[0].x,
            world.entities[0].y,
            world.entities[0].state
        ),
        (100, 100, 1)
    );
    assert!(!apply_s2c_to_world(
        &mut world,
        &S2cKind::ActorMotionPlan(plan)
    ));
    assert!(!apply_s2c_to_world(
        &mut world,
        &S2cKind::ActorMotionStopped(stop)
    ));
}

#[test]
fn wrong_map_unknown_actor_and_invalid_route_cannot_poison_ordering_metadata() {
    for case in 0..4 {
        // Arrange
        let (mut world, mut plan, _) = scene();
        match case {
            0 => plan.map_id = "other".into(),
            1 => plan.actor_id = "unknown".into(),
            2 => plan.speed = 0,
            _ => plan.waypoints.clear(),
        }
        let before = world.clone();
        // Act
        let accepted = apply_s2c_to_world(&mut world, &S2cKind::ActorMotionPlan(plan));
        // Assert
        assert!(!accepted);
        assert_eq!(world, before);
    }
}

#[test]
fn reaffirmation_is_idempotent_and_does_not_mutate_the_rendered_actor() {
    // Arrange: two transports may carry the same source packet to a nearby
    // teammate. Only a plan may start a motion track.
    let (mut world, plan, mut stop) = scene();
    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::ActorMotionPlan(plan.clone())
    ));
    let actor_before = world.entities[0].clone();
    let event = ActorRunReaffirmed {
        movement_id: plan.movement_id,
        reaffirm_seq: 1,
        actor_id: plan.actor_id.clone(),
        map_id: plan.map_id.clone(),
        server_time_ms: 1_200,
        x: 40,
        y: 50,
        dest_x: 300,
        dest_y: 400,
        speed: plan.speed,
        run_id: plan.run_id,
        assistant_runtime_revision: plan.assistant_runtime_revision,
    };

    // Act
    let accepted = apply_s2c_to_world(&mut world, &S2cKind::ActorRunReaffirmed(event.clone()));
    let duplicate = apply_s2c_to_world(&mut world, &S2cKind::ActorRunReaffirmed(event.clone()));

    // Assert: neither packet rewrites position/state, and the active plan can
    // still be stopped by its original movement ID.
    assert!(accepted);
    assert!(!duplicate);
    assert_eq!(world.entities[0], actor_before);
    stop.movement_id = plan.movement_id;
    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::ActorMotionStopped(stop)
    ));
    assert!(!apply_s2c_to_world(
        &mut world,
        &S2cKind::ActorRunReaffirmed(ActorRunReaffirmed {
            reaffirm_seq: 2,
            ..event
        })
    ));
}

#[test]
fn wrong_map_or_unknown_actor_reaffirmation_fails_closed() {
    for case in 0..2 {
        // Arrange
        let (mut world, plan, _) = scene();
        assert!(apply_s2c_to_world(
            &mut world,
            &S2cKind::ActorMotionPlan(plan.clone())
        ));
        let before = world.clone();
        let mut event = ActorRunReaffirmed {
            movement_id: plan.movement_id,
            reaffirm_seq: 1,
            actor_id: plan.actor_id.clone(),
            map_id: plan.map_id.clone(),
            server_time_ms: 1_100,
            x: 40,
            y: 50,
            dest_x: 100,
            dest_y: 100,
            speed: plan.speed,
            run_id: 0,
            assistant_runtime_revision: 0,
        };
        if case == 0 {
            event.map_id = "elsewhere".into();
        } else {
            event.actor_id = "missing".into();
        }

        // Act
        let accepted = apply_s2c_to_world(&mut world, &S2cKind::ActorRunReaffirmed(event));

        // Assert
        assert!(!accepted);
        assert_eq!(world, before);
    }
}

#[test]
fn out_of_range_reaffirm_speed_cannot_consume_a_valid_sequence() {
    // Arrange: source RecvSpcRun rejects speeds above ten.
    let (mut world, plan, _) = scene();
    assert!(apply_s2c_to_world(
        &mut world,
        &S2cKind::ActorMotionPlan(plan.clone())
    ));
    let event = ActorRunReaffirmed {
        movement_id: plan.movement_id,
        reaffirm_seq: 1,
        actor_id: plan.actor_id,
        map_id: plan.map_id,
        server_time_ms: 1_100,
        x: 40,
        y: 50,
        dest_x: 100,
        dest_y: 100,
        speed: 11,
        run_id: 0,
        assistant_runtime_revision: 0,
    };

    // Act
    let invalid = apply_s2c_to_world(&mut world, &S2cKind::ActorRunReaffirmed(event.clone()));
    let valid = apply_s2c_to_world(
        &mut world,
        &S2cKind::ActorRunReaffirmed(ActorRunReaffirmed { speed: 4, ..event }),
    );

    // Assert
    assert!(!invalid);
    assert!(valid);
}

#[test]
fn generated_flatbuffer_reaffirmation_decodes_into_typed_client_event() {
    // Arrange
    use crate::proto::wrapper::xlqy3::proto as p;
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let actor_id = builder.create_string("entity/player/队长");
    let map_id = builder.create_string("走廊");
    let position = p::MovePoint::create(&mut builder, &p::MovePointArgs { x: 96, y: 16 });
    let destination = p::MovePoint::create(&mut builder, &p::MovePointArgs { x: 416, y: 16 });
    let event = p::S2cActorRunReaffirmed::create(
        &mut builder,
        &p::S2cActorRunReaffirmedArgs {
            movement_id: 9,
            reaffirm_seq: 2,
            actor_id: Some(actor_id),
            map_id: Some(map_id),
            server_time_ms: 2_000,
            position: Some(position),
            destination: Some(destination),
            speed: 2,
            run_id: 7,
            assistant_runtime_revision: 3,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cActorRunReaffirmed,
            msg: Some(event.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);

    // Act
    let decoded = crate::decode_s2c(builder.finished_data());

    // Assert
    assert!(matches!(decoded, S2cKind::ActorRunReaffirmed(event)
        if event.movement_id == 9 && event.reaffirm_seq == 2
            && event.actor_id == "entity/player/队长" && event.map_id == "走廊"
            && (event.x, event.y) == (96, 16)
            && (event.dest_x, event.dest_y) == (416, 16)
            && event.run_id == 7 && event.assistant_runtime_revision == 3));
}

fn encoded_plan_with_requested_destination(raw: Option<(u16, u16)>) -> Vec<u8> {
    use crate::proto::wrapper::xlqy3::proto as p;
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let actor_id = builder.create_string("entity/player/队长");
    let map_id = builder.create_string("走廊");
    let from = p::MovePoint::create(&mut builder, &p::MovePointArgs { x: 96, y: 400 });
    let endpoint = p::MovePoint::create(&mut builder, &p::MovePointArgs { x: 288, y: 400 });
    let waypoints = builder.create_vector(&[endpoint]);
    let requested_destination =
        raw.map(|(x, y)| p::MovePoint::create(&mut builder, &p::MovePointArgs { x, y }));
    let plan = p::ActorMotionPlan::create(
        &mut builder,
        &p::ActorMotionPlanArgs {
            movement_id: 9,
            actor_id: Some(actor_id),
            map_id: Some(map_id),
            server_started_at_ms: 2_000,
            from: Some(from),
            waypoints: Some(waypoints),
            speed: 2,
            source: p::MotionPlanSource::Assistant,
            requested_destination,
            ..Default::default()
        },
    );
    let message = p::S2cActorMotionPlan::create(
        &mut builder,
        &p::S2cActorMotionPlanArgs { plan: Some(plan) },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cActorMotionPlan,
            msg: Some(message.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    builder.finished_data().to_vec()
}

#[test]
fn generated_motion_plan_preserves_raw_request_and_effective_endpoint() {
    // Arrange: the source request is off-centre, while its route ends on a cell centre.
    let bytes = encoded_plan_with_requested_destination(Some((300, 400)));

    // Act
    let decoded = crate::decode_s2c(&bytes);

    // Assert
    assert!(matches!(decoded, S2cKind::ActorMotionPlan(plan)
        if plan.requested_destination == Some((300, 400))
            && plan.waypoints.last() == Some(&(288, 400))));
}

#[test]
fn older_motion_plan_keeps_missing_request_distinct_from_zero_coordinates() {
    // Arrange: the appended field is absent in a pre-extension FlatBuffer.
    let bytes = encoded_plan_with_requested_destination(None);

    // Act
    let decoded = crate::decode_s2c(&bytes);

    // Assert
    assert!(matches!(decoded, S2cKind::ActorMotionPlan(plan)
        if plan.requested_destination.is_none()
            && plan.waypoints.last() == Some(&(288, 400))));
}

#[test]
fn legacy_peer_run_does_not_mutate_authoritative_position_or_invent_route() {
    // Arrange: source RecvSpcRun carries a raw destination, not a position
    // checkpoint. Remote presentation resolves its own typed path separately.
    let mut world = WorldSnapshot::default();
    world.entities.push(Entity {
        id: "entity/player/peer".into(),
        kind: "player".into(),
        x: 20,
        y: 30,
        state: 1,
        direction: 0,
        appearance_action: 23,
        ..Default::default()
    });

    // Act
    let applied = apply_s2c_to_world(
        &mut world,
        &S2cKind::PlayerRun {
            id: "entity/player/peer".into(),
            x: 20,
            y: 30,
            dest_x: 500,
            dest_y: 300,
            speed: 4,
        },
    );

    // Assert
    assert!(applied);
    let peer = &world.entities[0];
    assert_eq!((peer.x, peer.y), (20, 30));
    assert_eq!(peer.state, 1);
    assert_eq!(peer.direction, 0);
    assert_eq!(peer.appearance_action, 0);
}

#[test]
fn mounted_peer_stand_retains_mounted_pose_for_the_next_manual_run() {
    // Arrange: source Mpc::DoStand changes the action, not the mount.
    let mut world = WorldSnapshot::default();
    world.entities.push(Entity {
        id: "entity/player/peer".into(),
        kind: "player".into(),
        state: 4,
        ..Default::default()
    });

    // Act
    let applied = apply_s2c_to_world(
        &mut world,
        &S2cKind::PlayerStand {
            id: "entity/player/peer".into(),
            x: 20,
            y: 30,
            direction: 6,
            appearance_action: 0,
            contact_name: String::new(),
        },
    );

    // Assert
    assert!(applied);
    assert_eq!(world.entities[0].state, 4);
    assert_eq!((world.entities[0].x, world.entities[0].y), (20, 30));
}
