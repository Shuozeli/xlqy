use super::ManualPlayerRun;
use crate::{
    remote_presentation::RemotePresentation, ActorMotionPlan, ActorRunReaffirmed, Entity, MapCoord,
    MotionPlanSource, RemoteMotionPoint,
};

fn point(x: i32, y: i32) -> MapCoord {
    MapCoord { x, y }
}

fn actor() -> Entity {
    Entity {
        id: "entity/player/peer".into(),
        kind: "player".into(),
        state: 2,
        direction: 6,
        ..Default::default()
    }
}

fn plan() -> ActorMotionPlan {
    ActorMotionPlan {
        movement_id: 19,
        actor_id: actor().id,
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

fn renderer() -> RemotePresentation {
    let mut renderer = RemotePresentation::default();
    renderer.set_map("杭州城");
    renderer.apply_plan(plan(), 1_000);
    renderer
}

fn manual_run(destination: MapCoord) -> ManualPlayerRun {
    ManualPlayerRun {
        actor_id: actor().id,
        map_id: "杭州城".into(),
        destination,
        speed: 4,
        mounted: false,
    }
}

#[test]
fn manual_run_during_typed_assistant_route_defers_peer_path_until_waypoint() {
    // Arrange
    let mut renderer = renderer();
    let peer = actor();

    // Act: source DoRun changes only the destination while NPC_RUN is active.
    let immediate = renderer.apply_manual_run(manual_run(point(100, 100)), Some(&peer), 1_250);
    let before_boundary = renderer.begin_deferred_manual_paths(1_400);
    let still_old_route = renderer.project("杭州城", &mut [peer.clone()], 1_400)[0];
    let at_boundary = renderer.begin_deferred_manual_paths(1_500);

    // Assert: the original track reaches x=100 before the peer asks for the
    // new path, preserving the same movement id through the current leg.
    assert!(immediate.is_none());
    assert!(before_boundary.is_empty());
    assert_eq!(still_old_route, RemoteMotionPoint { x: 80.0, y: 0.0 });
    assert_eq!(at_boundary.len(), 1);
    assert_eq!(at_boundary[0].start, point(100, 0));
    assert_eq!(at_boundary[0].destination, point(100, 100));
    assert_eq!(
        renderer.project("杭州城", &mut [peer], 1_510)[0],
        RemoteMotionPoint { x: 100.0, y: 0.0 }
    );
}

#[test]
fn assistant_reaffirm_to_sampled_destination_cancels_pending_peer_turn() {
    // Arrange: a manual click has changed the remote DoRun destination.
    let mut renderer = renderer();
    let peer = actor();
    assert!(renderer
        .apply_manual_run(manual_run(point(100, 100)), Some(&peer), 1_250)
        .is_none());
    let reaffirm = ActorRunReaffirmed {
        movement_id: 19,
        reaffirm_seq: 1,
        actor_id: peer.id.clone(),
        map_id: "杭州城".into(),
        server_time_ms: 1_300,
        x: 60,
        y: 0,
        dest_x: 300,
        dest_y: 0,
        speed: 4,
        run_id: 7,
        assistant_runtime_revision: 2,
    };

    // Act: the next natural assistant callback repeats its sampled Run.
    let accepted = renderer.apply_reaffirm(&reaffirm, 1_300);
    let requests = renderer.begin_deferred_manual_paths(1_750);
    let continued = renderer.project("杭州城", &mut [peer], 1_750)[0];

    // Assert: that callback wins before the waypoint, so no manual path is
    // requested and the original movement id remains visible.
    assert!(accepted);
    assert!(requests.is_empty());
    assert_eq!(continued, RemoteMotionPoint { x: 150.0, y: 0.0 });
    assert_eq!(
        renderer.planned["entity/player/peer"].track.movement_id(),
        19
    );
}
