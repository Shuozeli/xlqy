use super::{apply_frame, run_event, stand_event, strict_source_query, PeerManualEvent};
use crate::{
    apply_movement_transport_events, Actions, MovementTransportEvent, RemoteMotions,
    ServerTimeline, Walker,
};
use bevy::prelude::Vec2;
use xlqy_core::{
    remote_presentation::ManualPathReply, ActorMotionEvent, ActorMotionPlan, ActorRunReaffirmed,
    Entity, MapCoord, MotionPlanSource, PathResponse, WorldSnapshot,
};

fn world() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "owner".into();
    world.char.map = "杭州城".into();
    world.entities.push(Entity {
        id: "entity/player/peer".into(),
        kind: "player".into(),
        x: 128,
        y: 96,
        state: 4,
        ..Default::default()
    });
    world
}

#[test]
fn visible_remote_player_run_requests_one_mounted_typed_path() {
    // Arrange
    let world = world();
    let event = run_event(&world, "entity/player/peer", MapCoord { x: 512, y: 256 }, 7).unwrap();
    let mut remote = RemoteMotions::default();

    // Act
    let requests = apply_frame(&world, &mut remote, vec![event], 1_000);

    // Assert
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].map_id, "杭州城");
    assert_eq!(requests[0].start, MapCoord { x: 128, y: 96 });
    assert_eq!(requests[0].destination, MapCoord { x: 512, y: 256 });
    assert!(requests[0].mounted);
}

#[test]
fn duplicate_run_and_typed_reply_do_not_request_a_second_route() {
    // Arrange
    let world = world();
    let mut remote = RemoteMotions::default();
    let first = run_event(&world, "entity/player/peer", MapCoord { x: 512, y: 256 }, 7).unwrap();
    let request = apply_frame(&world, &mut remote, vec![first], 1_000).remove(0);
    let repeated = run_event(&world, "entity/player/peer", MapCoord { x: 900, y: 900 }, 5).unwrap();
    let reply = PeerManualEvent::PathReply(ManualPathReply {
        request: request.clone(),
        path: Some(PathResponse {
            request_end: request.destination,
            effective_end: MapCoord { x: 512, y: 256 },
            waypoints: vec![MapCoord { x: 512, y: 256 }],
            ..Default::default()
        }),
    });

    // Act
    let extra = apply_frame(&world, &mut remote, vec![repeated, reply], 1_050);

    // Assert
    assert!(extra.is_empty());
}

#[test]
fn unknown_or_local_actor_run_is_not_sent_to_path_service() {
    // Arrange
    let mut world = world();
    world.entities.push(Entity {
        id: "entity/player/owner".into(),
        kind: "player".into(),
        ..Default::default()
    });

    // Act
    let unknown = run_event(&world, "entity/player/absent", MapCoord { x: 5, y: 6 }, 4);
    let local = run_event(&world, "entity/player/owner", MapCoord { x: 5, y: 6 }, 4);
    let stand = stand_event(&world, "entity/player/absent", MapCoord { x: 1, y: 2 });

    // Assert
    assert!(unknown.is_none());
    assert!(local.is_none());
    assert!(stand.is_none());
}

#[test]
fn run_before_peer_introduction_is_rejected_until_a_later_source_run() {
    // Arrange: original RecvSpcRun does FindName and ignores an absent Mpc.
    let mut world = world();
    let peer = world.entities.remove(0);
    let mut remote = RemoteMotions::default();
    let early = run_event(&world, &peer.id, MapCoord { x: 512, y: 256 }, 7);
    world.entities.push(peer);

    // Act: introducing the actor alone does not fabricate/replay an old Run.
    let after_introduction = apply_frame(&world, &mut remote, Vec::new(), 1_000);
    let next = run_event(&world, "entity/player/peer", MapCoord { x: 512, y: 256 }, 7).unwrap();
    let after_next_run = apply_frame(&world, &mut remote, vec![next], 1_010);

    // Assert
    assert!(early.is_none());
    assert!(after_introduction.is_empty());
    assert_eq!(after_next_run.len(), 1);
    assert_eq!(after_next_run[0].start, MapCoord { x: 128, y: 96 });
}

#[test]
fn remote_path_query_requires_source_path_without_direct_segment_fallback() {
    // Arrange
    let world = world();
    let mut remote = RemoteMotions::default();
    let run = run_event(&world, "entity/player/peer", MapCoord { x: 512, y: 256 }, 7).unwrap();
    let request = apply_frame(&world, &mut remote, vec![run], 1_000).remove(0);

    // Act
    let query = strict_source_query(&request, "%E6%9D%AD%E5%B7%9E%E5%9F%8E");

    // Assert
    assert_eq!(query, "map=%E6%9D%AD%E5%B7%9E%E5%9F%8E&start_x=128&start_y=96&end_x=512&end_y=256&mounted=true&strict_source=true");
}

#[test]
fn strict_path_422_holds_peer_even_if_a_later_visibility_snapshot_moves() {
    // Arrange: web fetch_fbs maps HTTP 422 to None in the typed reply.
    let mut world = world();
    let mut remote = RemoteMotions::default();
    let run = run_event(&world, "entity/player/peer", MapCoord { x: 512, y: 256 }, 7).unwrap();
    let request = apply_frame(&world, &mut remote, vec![run], 1_000).remove(0);
    world.entities[0].x = 600;
    world.entities[0].y = 400;

    // Act
    let requests = apply_frame(
        &world,
        &mut remote,
        vec![PeerManualEvent::PathReply(ManualPathReply {
            request,
            path: None,
        })],
        1_010,
    );
    let mut rendered = world.entities.clone();
    let position = remote.0.project(&world.char.map, &mut rendered, 2_000)[0];

    // Assert
    assert!(requests.is_empty());
    assert_eq!(position.x, 128.0);
    assert_eq!(position.y, 96.0);
    assert_eq!(rendered[0].state, 4);
}

fn assistant_plan_for_same_frame_test() -> ActorMotionPlan {
    ActorMotionPlan {
        movement_id: 19,
        actor_id: "entity/player/peer".into(),
        map_id: "杭州城".into(),
        server_started_at_ms: 1_000,
        from_x: 0,
        from_y: 0,
        waypoints: vec![(100, 0), (200, 0), (300, 0)],
        speed: 4,
        direction: 6,
        mounted: false,
        source: MotionPlanSource::Assistant,
        run_id: 7,
        assistant_runtime_revision: 2,
        requested_destination: Some((300, 0)),
    }
}

fn requests_after_same_frame_order(run_first: bool) -> usize {
    let mut world = world();
    world.entities[0].x = 0;
    world.entities[0].y = 0;
    world.entities[0].state = 2;
    let mut walker = Walker::default();
    let mut remote = RemoteMotions::default();
    let timeline = ServerTimeline::default();
    let mut actions = Actions::default();
    apply_movement_transport_events(
        &world,
        0,
        1_000,
        vec![MovementTransportEvent::Typed(ActorMotionEvent::Plan(
            assistant_plan_for_same_frame_test(),
        ))],
        &mut walker,
        &mut remote,
        &timeline,
        &mut actions,
    );
    let manual = MovementTransportEvent::PeerManual(
        run_event(&world, "entity/player/peer", MapCoord { x: 100, y: 100 }, 4).unwrap(),
    );
    let reaffirm =
        MovementTransportEvent::Typed(ActorMotionEvent::Reaffirmed(ActorRunReaffirmed {
            movement_id: 19,
            reaffirm_seq: 1,
            actor_id: "entity/player/peer".into(),
            map_id: "杭州城".into(),
            server_time_ms: 1_300,
            x: 60,
            y: 0,
            dest_x: 300,
            dest_y: 0,
            speed: 4,
            run_id: 7,
            assistant_runtime_revision: 2,
        }));
    let ordered = if run_first {
        vec![manual, reaffirm]
    } else {
        vec![reaffirm, manual]
    };
    apply_movement_transport_events(
        &world,
        0,
        1_300,
        ordered,
        &mut walker,
        &mut remote,
        &timeline,
        &mut actions,
    );
    apply_movement_transport_events(
        &world,
        0,
        1_500,
        Vec::new(),
        &mut walker,
        &mut remote,
        &timeline,
        &mut actions,
    )
    .len()
}

#[test]
fn same_frame_raw_run_then_assistant_reaffirm_keeps_the_sampled_route() {
    // Arrange/Act: wire order is manual Run, then natural Assistant DoRun.
    let requests = requests_after_same_frame_order(true);

    // Assert: the sampled destination wins before the waypoint.
    assert_eq!(requests, 0);
}

#[test]
fn same_frame_reaffirm_then_raw_run_requests_the_manual_turn() {
    // Arrange/Act: reversing the wire messages must reverse the outcome.
    let requests = requests_after_same_frame_order(false);

    // Assert: the later manual destination owns the next waypoint turn.
    assert_eq!(requests, 1);
}

#[test]
fn same_frame_typed_plan_then_reaffirm_keeps_the_local_track_after_baseline() {
    // Arrange: one placement revision and two typed messages arrive before
    // the next render frame. Reapplying the same revision must be idempotent.
    let world = world();
    let mut walker = Walker::default();
    let mut remote = RemoteMotions::default();
    let mut timeline = ServerTimeline::default();
    timeline.0.observe(1_000, 1_000);
    let mut actions = Actions::default();
    let mut plan = assistant_plan_for_same_frame_test();
    plan.actor_id = "entity/player/owner".into();
    let reaffirm = ActorRunReaffirmed {
        movement_id: plan.movement_id,
        reaffirm_seq: 1,
        actor_id: plan.actor_id.clone(),
        map_id: plan.map_id.clone(),
        server_time_ms: 1_300,
        x: 60,
        y: 0,
        dest_x: 300,
        dest_y: 0,
        speed: 4,
        run_id: plan.run_id,
        assistant_runtime_revision: plan.assistant_runtime_revision,
    };

    // Act
    let requests = apply_movement_transport_events(
        &world,
        1,
        1_300,
        vec![
            MovementTransportEvent::Typed(ActorMotionEvent::Plan(plan)),
            MovementTransportEvent::Typed(ActorMotionEvent::Reaffirmed(reaffirm)),
        ],
        &mut walker,
        &mut remote,
        &timeline,
        &mut actions,
    );

    // Assert: the second baseline pass did not clear the first typed route.
    assert!(requests.is_empty());
    assert_eq!(walker.applied_placement_revision, 1);
    assert_eq!(walker.server_motion.as_ref().unwrap().movement_id(), 19);
    assert!((walker.pos.x - 60.0).abs() < 0.01);
    assert_eq!(walker.pos.y, 0.0);
}

#[test]
fn owner_raw_run_defers_unowned_local_route_without_echoing_or_ending_it() {
    // Arrange: the owner is in a locally predicted source Run, not a typed
    // Assistant route. The callback sends its sampled destination to the owner.
    let world = world();
    let mut walker = Walker::from(xlqy_movement::Walker {
        pos: Vec2::new(50.0, 0.0),
        have_pos: true,
        target: Some(Vec2::new(100.0, 0.0)),
        waypoints: vec![Vec2::new(200.0, 0.0)],
        route_destination: Some(Vec2::new(200.0, 0.0)),
        last_map: "杭州城".into(),
        run_active: true,
        moving: true,
        ..Default::default()
    });
    let mut remote = RemoteMotions::default();
    let timeline = ServerTimeline::default();
    let mut actions = Actions::default();

    // Act
    let requests = apply_movement_transport_events(
        &world,
        0,
        1_300,
        vec![MovementTransportEvent::LocalRun {
            destination: Vec2::new(300.0, 0.0),
        }],
        &mut walker,
        &mut remote,
        &timeline,
        &mut actions,
    );

    // Assert
    assert!(requests.is_empty());
    assert!(walker.run_active);
    assert_eq!(walker.target, Some(Vec2::new(100.0, 0.0)));
    assert_eq!(walker.waypoints, vec![Vec2::new(200.0, 0.0)]);
    assert_eq!(
        walker.pending_source_destination,
        Some(Vec2::new(300.0, 0.0))
    );
}
