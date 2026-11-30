use super::{ManualPathReply, ManualPlayerRun, ManualPlayerStand};
use crate::{
    remote_presentation::RemotePresentation, ActorMotionPlan, Entity, MapCoord, MotionPlanSource,
    PathResponse, RemoteMotionPoint,
};

fn actor() -> Entity {
    Entity {
        id: "entity/player/peer".into(),
        kind: "player".into(),
        hp: 100,
        hp_max: 100,
        direction: 6,
        state: 1,
        ..Default::default()
    }
}

fn run(destination: MapCoord, speed: u8) -> ManualPlayerRun {
    ManualPlayerRun {
        actor_id: actor().id,
        map_id: "杭州城".into(),
        destination,
        speed,
        mounted: false,
    }
}

fn point(x: i32, y: i32) -> MapCoord {
    MapCoord { x, y }
}

fn response(request_end: MapCoord, waypoints: Vec<MapCoord>) -> PathResponse {
    PathResponse {
        request_end,
        effective_end: *waypoints.last().unwrap_or(&request_end),
        waypoints,
        ..Default::default()
    }
}

fn renderer() -> RemotePresentation {
    let mut renderer = RemotePresentation::default();
    renderer.set_map("杭州城");
    renderer
}

#[test]
fn peer_uses_typed_turning_path_and_never_jumps_to_run_destination() {
    // Arrange
    let mut renderer = renderer();
    let authority = actor();
    let request = renderer
        .apply_manual_run(run(point(100, 100), 4), Some(&authority), 1_000)
        .unwrap();
    let mut pending = vec![authority.clone()];

    // Act
    let waiting = renderer.project("杭州城", &mut pending, 1_050);
    let accepted = renderer.apply_manual_path_reply(
        ManualPathReply {
            request,
            path: Some(response(
                point(100, 100),
                vec![point(100, 0), point(100, 100)],
            )),
        },
        1_100,
    );
    let samples: Vec<_> = [1_350, 1_850, 2_600]
        .into_iter()
        .map(|time| {
            let mut view = vec![authority.clone()];
            let position = renderer.project("杭州城", &mut view, time)[0];
            (position, view[0].direction, view[0].state)
        })
        .collect();

    // Assert
    assert_eq!(waiting, vec![RemoteMotionPoint { x: 0.0, y: 0.0 }]);
    assert_eq!(pending[0].state, 1);
    assert!(accepted);
    assert_eq!(
        samples,
        vec![
            (RemoteMotionPoint { x: 50.0, y: 0.0 }, 6, 2),
            (RemoteMotionPoint { x: 100.0, y: 25.0 }, 0, 2),
            (RemoteMotionPoint { x: 100.0, y: 100.0 }, 0, 1),
        ]
    );
    assert_eq!((authority.x, authority.y, authority.state), (0, 0, 1));
}

#[test]
fn repeated_run_keeps_first_route_and_reanchors_new_speed() {
    // Arrange
    let mut renderer = renderer();
    let authority = actor();
    let request = renderer
        .apply_manual_run(run(point(100, 100), 4), Some(&authority), 1_000)
        .unwrap();
    assert!(renderer.apply_manual_path_reply(
        ManualPathReply {
            request,
            path: Some(response(
                point(100, 100),
                vec![point(100, 0), point(100, 100)]
            )),
        },
        1_000,
    ));

    // Act: source DoRun while already running updates speed but does not FindPath.
    let replacement = renderer.apply_manual_run(run(point(300, 300), 2), Some(&authority), 1_250);
    let mut view = vec![authority];
    let at_new_rate = renderer.project("杭州城", &mut view, 1_500)[0];

    // Assert
    assert!(replacement.is_none());
    assert_eq!(at_new_rate, RemoteMotionPoint { x: 75.0, y: 0.0 });
    assert_eq!(view[0].state, 2);
    assert_eq!(
        renderer.manual["entity/player/peer"].request.destination,
        point(100, 100)
    );
}

#[test]
fn stale_reply_after_stand_and_new_run_cannot_resurrect_old_route() {
    // Arrange
    let mut renderer = renderer();
    let authority = actor();
    let old = renderer
        .apply_manual_run(run(point(100, 100), 4), Some(&authority), 1_000)
        .unwrap();
    assert!(renderer.apply_manual_stand(
        &ManualPlayerStand {
            actor_id: authority.id.clone(),
            map_id: "杭州城".into(),
            position: point(10, 0),
        },
        1_010,
    ));
    let next = renderer
        .apply_manual_run(run(point(20, 0), 4), Some(&authority), 1_020)
        .unwrap();

    // Act
    let stale = renderer.apply_manual_path_reply(
        ManualPathReply {
            request: old,
            path: Some(response(point(100, 100), vec![point(100, 100)])),
        },
        1_030,
    );
    let fresh = renderer.apply_manual_path_reply(
        ManualPathReply {
            request: next,
            path: Some(response(point(20, 0), vec![point(20, 0)])),
        },
        1_040,
    );

    // Assert
    assert!(!stale);
    assert!(fresh);
    let mut view = vec![authority];
    assert_eq!(
        renderer.project("杭州城", &mut view, 1_090)[0],
        RemoteMotionPoint { x: 20.0, y: 0.0 }
    );
}

#[test]
fn missing_or_malformed_path_fails_closed_without_direct_segment() {
    for path in [
        None,
        Some(response(point(99, 100), vec![point(100, 100)])),
        Some(response(point(100, 100), Vec::new())),
    ] {
        // Arrange
        let mut renderer = renderer();
        let authority = actor();
        let request = renderer
            .apply_manual_run(run(point(100, 100), 4), Some(&authority), 1_000)
            .unwrap();

        // Act
        let accepted = renderer.apply_manual_path_reply(ManualPathReply { request, path }, 1_010);
        let mut drifted_authority = authority;
        drifted_authority.x = 500;
        drifted_authority.y = 500;
        let mut view = vec![drifted_authority];
        let position = renderer.project("杭州城", &mut view, 2_000)[0];

        // Assert
        assert!(!accepted);
        assert_eq!(position, RemoteMotionPoint { x: 0.0, y: 0.0 });
        assert!(renderer.manual.contains_key("entity/player/peer"));
        assert_eq!(view[0].state, 1);
    }
}

#[test]
fn new_manual_run_can_retry_after_a_missing_source_path() {
    // Arrange
    let mut renderer = renderer();
    let authority = actor();
    let failed_request = renderer
        .apply_manual_run(run(point(100, 0), 4), Some(&authority), 1_000)
        .unwrap();
    assert!(!renderer.apply_manual_path_reply(
        ManualPathReply {
            request: failed_request.clone(),
            path: None,
        },
        1_010,
    ));

    // Act
    let retry = renderer
        .apply_manual_run(run(point(0, 100), 4), Some(&authority), 1_020)
        .unwrap();
    let stale = renderer.apply_manual_path_reply(
        ManualPathReply {
            request: failed_request,
            path: Some(response(point(100, 0), vec![point(100, 0)])),
        },
        1_030,
    );

    // Assert
    assert_eq!(retry.start, point(0, 0));
    assert_eq!(retry.destination, point(0, 100));
    assert!(!stale);
    assert_eq!(renderer.manual["entity/player/peer"].request, retry);
}

#[test]
fn map_reset_invalidates_in_flight_peer_path() {
    // Arrange
    let mut renderer = renderer();
    let request = renderer
        .apply_manual_run(run(point(100, 0), 4), Some(&actor()), 1_000)
        .unwrap();

    // Act
    renderer.set_map("七星洞");
    let accepted = renderer.apply_manual_path_reply(
        ManualPathReply {
            request,
            path: Some(response(point(100, 0), vec![point(100, 0)])),
        },
        1_010,
    );

    // Assert
    assert!(!accepted);
    assert!(renderer.manual.is_empty());
}

#[test]
fn unversioned_manual_stand_does_not_cancel_an_assistant_motion_plan() {
    // Arrange: the typed plan owns this actor independently of source Run.
    let mut renderer = renderer();
    let authority = actor();
    renderer.apply_plan(
        ActorMotionPlan {
            movement_id: 8,
            actor_id: authority.id.clone(),
            map_id: "杭州城".into(),
            server_started_at_ms: 1_000,
            from_x: 0,
            from_y: 0,
            waypoints: vec![(100, 0)],
            speed: 4,
            direction: 6,
            mounted: false,
            source: MotionPlanSource::Assistant,
            run_id: 1,
            assistant_runtime_revision: 1,
            requested_destination: None,
        },
        1_000,
    );

    // Act
    let removed = renderer.apply_manual_stand(
        &ManualPlayerStand {
            actor_id: authority.id.clone(),
            map_id: "杭州城".into(),
            position: point(0, 0),
        },
        1_010,
    );
    let mut view = vec![authority];
    let rendered = renderer.project("杭州城", &mut view, 1_250)[0];

    // Assert
    assert!(!removed);
    assert_eq!(rendered, RemoteMotionPoint { x: 50.0, y: 0.0 });
    assert_eq!(view[0].state, 2);
}
