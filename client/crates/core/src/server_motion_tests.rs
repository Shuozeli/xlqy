use super::*;

fn plan() -> ActorMotionPlan {
    ActorMotionPlan {
        movement_id: 9,
        actor_id: "entity/player/侠客".into(),
        map_id: "武夷山".into(),
        server_started_at_ms: 10_000,
        from_x: 100,
        from_y: 100,
        waypoints: vec![(300, 100), (300, 200)],
        speed: 4,
        direction: 6,
        mounted: false,
        source: MotionPlanSource::Assistant,
        run_id: 7,
        assistant_runtime_revision: 2,
        requested_destination: Some((340, 215)),
    }
}

#[test]
fn samples_every_render_instant_across_waypoints() {
    let track = ActorMotionTrack::new(plan(), 1_000).unwrap();
    assert_eq!(track.plan.requested_destination, Some((340, 215)));
    assert_eq!(track.plan.waypoints.last(), Some(&(300, 200)));
    assert_eq!(
        track.sample(1_500).position,
        RemoteMotionPoint { x: 200.0, y: 100.0 }
    );
    assert_eq!(
        track.sample(2_000).position,
        RemoteMotionPoint { x: 300.0, y: 100.0 }
    );
    assert_eq!(
        track.sample(2_500).position,
        RemoteMotionPoint { x: 300.0, y: 150.0 }
    );
    assert_eq!(
        track.sample(3_000).position,
        RemoteMotionPoint { x: 300.0, y: 200.0 }
    );
    assert!(!track.sample(3_000).moving);
}

#[test]
fn pause_is_naturally_stable_when_render_time_does_not_advance() {
    let track = ActorMotionTrack::new(plan(), 500).unwrap();
    assert_eq!(track.sample(900), track.sample(900));
}

#[test]
fn stale_stop_cannot_terminate_a_newer_plan() {
    let track = ActorMotionTrack::new(plan(), 0).unwrap();
    let stale = ActorMotionStopped {
        movement_id: 8,
        actor_id: track.actor_id().into(),
        map_id: track.map_id().into(),
        server_time_ms: 11_000,
        x: 120,
        y: 100,
        direction: 6,
        reason: MotionStopReason::Replanned,
    };
    assert!(!track.accepts_stop(&stale));
}

#[test]
fn accepted_mid_run_speed_change_reanchors_without_a_position_jump() {
    // Arrange: 2 speed has carried the same retained route for 500 ms.
    let mut initial = plan();
    initial.speed = 2;
    let mut track = ActorMotionTrack::new(initial.clone(), 1_000).unwrap();
    let reaffirm = ActorRunReaffirmed {
        movement_id: initial.movement_id,
        reaffirm_seq: 1,
        actor_id: initial.actor_id.clone(),
        map_id: initial.map_id.clone(),
        server_time_ms: 10_500,
        x: 150,
        y: 100,
        dest_x: 300,
        dest_y: 200,
        speed: 4,
        run_id: initial.run_id,
        assistant_runtime_revision: initial.assistant_runtime_revision,
    };
    let before = track.sample(1_500);

    // Act
    let accepted = track.apply_reaffirm(&reaffirm, 1_500);

    // Assert: position is continuous, future frames use speed 4, and the
    // source route and movement ID remain the same across its waypoint.
    assert!(accepted);
    assert_eq!(before.position, RemoteMotionPoint { x: 150.0, y: 100.0 });
    assert_eq!(track.sample(1_500), before);
    assert_eq!(
        track.sample(1_750).position,
        RemoteMotionPoint { x: 200.0, y: 100.0 }
    );
    assert_eq!(
        track.sample(2_500).position,
        RemoteMotionPoint { x: 300.0, y: 125.0 }
    );
    assert_eq!(track.movement_id(), initial.movement_id);
    assert_eq!(track.plan.waypoints, initial.waypoints);
}

#[test]
fn stale_or_mismatched_reaffirm_cannot_change_an_active_track() {
    // Arrange
    let mut track = ActorMotionTrack::new(plan(), 1_000).unwrap();
    let mut event = ActorRunReaffirmed {
        movement_id: track.movement_id(),
        reaffirm_seq: 1,
        actor_id: track.actor_id().into(),
        map_id: track.map_id().into(),
        server_time_ms: 10_500,
        x: 200,
        y: 100,
        dest_x: 300,
        dest_y: 200,
        speed: 2,
        run_id: track.run_id(),
        assistant_runtime_revision: 2,
    };

    // Act
    assert!(track.apply_reaffirm(&event, 1_500));
    let accepted_sample = track.sample(1_750);
    let duplicate = track.apply_reaffirm(&event, 1_750);
    event.reaffirm_seq = 2;
    event.movement_id += 1;
    let newer_plan_id = track.apply_reaffirm(&event, 1_750);
    event.movement_id -= 1;
    event.map_id = "别图".into();
    let wrong_map = track.apply_reaffirm(&event, 1_750);

    // Assert
    assert!(!duplicate);
    assert!(!newer_plan_id);
    assert!(!wrong_map);
    assert_eq!(track.sample(1_750), accepted_sample);
}

#[test]
fn a_mounted_staircase_plan_is_drawn_in_one_direction() {
    // Arrange: alternating one-cell legs, as source FindPath returns.
    let mut at = (100, 100);
    let waypoints = (0..10)
        .map(|step| {
            at = (at.0 + 64, at.1 + if step % 2 == 0 { 32 } else { 0 });
            at
        })
        .collect();
    let staircase = ActorMotionPlan {
        waypoints,
        speed: 9,
        mounted: true,
        ..plan()
    };
    let track = ActorMotionTrack::new(staircase, 1_000).unwrap();

    // Act
    let directions = (0..1_400)
        .step_by(16)
        .map(|ms| track.sample(1_000 + ms).direction)
        .collect::<Vec<_>>();

    // Assert
    let turns = directions.windows(2).filter(|w| w[0] != w[1]).count();
    assert!(turns <= 1, "{directions:?}");
}
