use std::time::Duration;

use super::state::{PathDestination, PendingState};
use xlqy_core::{remote_presentation::ManualPathRequest, MapCoord};

fn local(map: &str, end: (i32, i32)) -> PathDestination {
    PathDestination::Local {
        map: map.into(),
        end: MapCoord { x: end.0, y: end.1 },
    }
}

fn remote(id: u64) -> PathDestination {
    PathDestination::Remote(ManualPathRequest {
        actor_id: format!("actor-{id}"),
        map_id: "杭州城".into(),
        request_id: id,
        start: MapCoord { x: 1, y: 2 },
        destination: MapCoord { x: 3, y: 4 },
        mounted: false,
    })
}

#[test]
fn correlated_path_rejects_wrong_map_and_destination_without_consuming_request() {
    // Arrange
    let mut state = PendingState::default();
    let id = state
        .reserve_path(local("杭州城", (30, 40)), Duration::ZERO)
        .unwrap();

    // Act
    let wrong_map = state.take_path(id, "七星洞", Some(MapCoord { x: 30, y: 40 }));
    let wrong_end = state.take_path(id, "杭州城", Some(MapCoord { x: 31, y: 40 }));
    let correct = state.take_path(id, "杭州城", Some(MapCoord { x: 30, y: 40 }));

    // Assert
    assert!(wrong_map.is_none());
    assert!(wrong_end.is_none());
    assert!(matches!(correct, Some(PathDestination::Local { .. })));
    assert!(state.take_path(id, "杭州城", None).is_none());
}

#[test]
fn later_local_click_supersedes_prior_click_but_not_remote_actor_request() {
    // Arrange
    let mut state = PendingState::default();
    let now = Duration::ZERO;
    let first_local = state.reserve_path(local("杭州城", (1, 1)), now).unwrap();
    let peer = state.reserve_path(remote(99), now).unwrap();

    // Act
    let later_local = state.reserve_path(local("杭州城", (2, 2)), now).unwrap();

    // Assert
    assert!(state.take_path(first_local, "杭州城", None).is_none());
    assert!(matches!(
        state.take_path(peer, "杭州城", None),
        Some(PathDestination::Remote(_))
    ));
    assert!(matches!(
        state.take_path(later_local, "杭州城", None),
        Some(PathDestination::Local { .. })
    ));
}

#[test]
fn pending_paths_are_bounded_and_time_out() {
    // Arrange
    let mut state = PendingState::default();
    let now = Duration::ZERO;
    for id in 0..32 {
        assert!(state.reserve_path(remote(id), now).is_some());
    }

    // Act
    let over_capacity = state.reserve_path(remote(33), now);
    let before_timeout = state.expire(now + Duration::from_secs(7));
    let after_timeout = state.expire(now + Duration::from_secs(8));

    // Assert
    assert!(over_capacity.is_none());
    assert!(before_timeout.is_empty());
    assert_eq!(after_timeout.len(), 32);
}
