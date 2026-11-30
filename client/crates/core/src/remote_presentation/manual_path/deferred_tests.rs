use super::{ManualPathReply, ManualPlayerRun};
use crate::{
    remote_presentation::RemotePresentation, Entity, MapCoord, PathResponse, RemoteMotionPoint,
};

fn point(x: i32, y: i32) -> MapCoord {
    MapCoord { x, y }
}

fn actor() -> Entity {
    Entity {
        id: "entity/player/peer".into(),
        kind: "player".into(),
        hp: 100,
        hp_max: 100,
        state: 1,
        direction: 6,
        ..Default::default()
    }
}

fn run(destination: MapCoord) -> ManualPlayerRun {
    ManualPlayerRun {
        actor_id: actor().id,
        map_id: "杭州城".into(),
        destination,
        speed: 4,
        mounted: false,
    }
}

fn response(request_end: MapCoord, waypoints: Vec<MapCoord>) -> PathResponse {
    PathResponse {
        request_end,
        effective_end: *waypoints.last().unwrap(),
        waypoints,
        ..Default::default()
    }
}

#[test]
fn changed_run_destination_repaths_only_at_next_nonterminal_waypoint() {
    // Arrange: the peer is already on a three-waypoint source route.
    let mut renderer = RemotePresentation::default();
    renderer.set_map("杭州城");
    let authority = actor();
    let initial = renderer
        .apply_manual_run(run(point(300, 0)), Some(&authority), 1_000)
        .unwrap();
    assert!(renderer.apply_manual_path_reply(
        ManualPathReply {
            request: initial,
            path: Some(response(
                point(300, 0),
                vec![point(100, 0), point(200, 0), point(300, 0)],
            )),
        },
        1_000,
    ));

    // Act: DoRun while running records a new raw destination, but the peer
    // continues its current segment until the first nonterminal waypoint.
    let immediate = renderer.apply_manual_run(run(point(100, 100)), Some(&authority), 1_250);
    let before_boundary = renderer.begin_deferred_manual_paths(1_400);
    let mut view = vec![authority.clone()];
    let still_old_route = renderer.project("杭州城", &mut view, 1_400)[0];
    let at_boundary = renderer.begin_deferred_manual_paths(1_500);
    let mut waiting = vec![authority.clone()];
    let held = renderer.project("杭州城", &mut waiting, 1_505)[0];

    // Assert: a second typed path request starts exactly at the reached
    // waypoint and never invents the turn before the response arrives.
    assert!(immediate.is_none());
    assert!(before_boundary.is_empty());
    assert_eq!(still_old_route, RemoteMotionPoint { x: 80.0, y: 0.0 });
    assert_eq!(at_boundary.len(), 1);
    assert_eq!(at_boundary[0].start, point(100, 0));
    assert_eq!(at_boundary[0].destination, point(100, 100));
    assert_eq!(held, RemoteMotionPoint { x: 100.0, y: 0.0 });
    assert_eq!(waiting[0].state, 1);

    // Arrange/Act/Assert a typed response to the deferred request.
    assert!(renderer.apply_manual_path_reply(
        ManualPathReply {
            request: at_boundary[0].clone(),
            path: Some(response(point(100, 100), vec![point(100, 100)])),
        },
        1_510,
    ));
    let mut view = vec![authority];
    assert_eq!(
        renderer.project("杭州城", &mut view, 1_760)[0],
        RemoteMotionPoint { x: 100.0, y: 25.0 }
    );
    assert_eq!(view[0].state, 2);
}

#[test]
fn changed_destination_at_terminal_waypoint_does_not_invent_a_second_path() {
    // Arrange: source OnRun stands at the last waypoint before checking its
    // changed-destination field.
    let mut renderer = RemotePresentation::default();
    renderer.set_map("杭州城");
    let authority = actor();
    let request = renderer
        .apply_manual_run(run(point(100, 0)), Some(&authority), 1_000)
        .unwrap();
    assert!(renderer.apply_manual_path_reply(
        ManualPathReply {
            request,
            path: Some(response(point(100, 0), vec![point(100, 0)])),
        },
        1_000,
    ));
    assert!(renderer
        .apply_manual_run(run(point(100, 100)), Some(&authority), 1_250)
        .is_none());

    // Act
    let requests = renderer.begin_deferred_manual_paths(1_600);
    let mut view = vec![authority];
    let position = renderer.project("杭州城", &mut view, 1_600)[0];

    // Assert
    assert!(requests.is_empty());
    assert_eq!(position, RemoteMotionPoint { x: 100.0, y: 0.0 });
    assert_eq!(view[0].state, 1);
}
