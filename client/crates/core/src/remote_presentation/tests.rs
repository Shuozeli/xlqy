use super::RemotePresentation;
use crate::{
    ActorMotionPlan, ActorMotionStopped, ActorRunReaffirmed, Entity, MotionPlanSource,
    MotionStopReason, RemoteMotionPoint,
};

fn plan() -> ActorMotionPlan {
    ActorMotionPlan {
        movement_id: 2,
        actor_id: "pet".into(),
        map_id: "map".into(),
        server_started_at_ms: 1_000,
        from_x: 0,
        from_y: 0,
        waypoints: vec![(100, 0), (100, 100)],
        speed: 4,
        direction: 6,
        mounted: false,
        source: MotionPlanSource::Scripted,
        run_id: 0,
        assistant_runtime_revision: 0,
        requested_destination: None,
    }
}

fn scene() -> (RemotePresentation, Entity) {
    let mut renderer = RemotePresentation::default();
    renderer.set_map("map");
    renderer.apply_plan(plan(), 1_000);
    let entity = Entity {
        id: "pet".into(),
        kind: "pet".into(),
        hp: 100,
        hp_max: 100,
        state: 2,
        direction: 6,
        ..Default::default()
    };
    (renderer, entity)
}

fn standing_player_scene() -> (RemotePresentation, Entity) {
    let mut renderer = RemotePresentation::default();
    renderer.set_map("map");
    let mut announced = plan();
    announced.actor_id = "entity/player/peer".into();
    renderer.apply_plan(announced, 1_000);
    let entity = Entity {
        id: "entity/player/peer".into(),
        kind: "player".into(),
        hp: 100,
        hp_max: 100,
        state: 1,
        direction: 6,
        appearance_action: 1,
        ..Default::default()
    };
    (renderer, entity)
}

#[test]
fn typed_plan_runs_a_remote_player_even_before_stand_snapshot_changes() {
    // Arrange: assistant plans are broadcast without a legacy PlayerRun, so
    // the peer's last authoritative snapshot may still say Stand.
    let (mut renderer, authority) = standing_player_scene();
    let mut view = vec![authority.clone()];

    // Act
    let positions = renderer.project("map", &mut view, 1_250);

    // Assert: only the render copy moves; the snapshot remains untouched.
    assert_eq!(positions[0], RemoteMotionPoint { x: 50.0, y: 0.0 });
    assert_eq!(
        (view[0].state, view[0].direction, view[0].appearance_action),
        (2, 6, 0)
    );
    assert_eq!(
        (
            authority.x,
            authority.y,
            authority.state,
            authority.appearance_action
        ),
        (0, 0, 1, 1),
    );
    assert!(renderer.planned.contains_key("entity/player/peer"));
}

#[test]
fn typed_stop_returns_remote_player_to_authoritative_stand() {
    // Arrange
    let (mut renderer, mut authority) = standing_player_scene();
    renderer.apply_stop(
        &ActorMotionStopped {
            movement_id: 2,
            actor_id: authority.id.clone(),
            map_id: "map".into(),
            server_time_ms: 1_250,
            x: 50,
            y: 0,
            direction: 6,
            reason: MotionStopReason::Blocked,
        },
        1_250,
    );
    authority.x = 50;
    let mut view = vec![authority];

    // Act
    let positions = renderer.project("map", &mut view, 1_500);

    // Assert
    assert_eq!(positions[0], RemoteMotionPoint { x: 50.0, y: 0.0 });
    assert_eq!(view[0].state, 1);
    assert!(renderer.planned.is_empty());
}

#[test]
fn path_turn_and_arrival_update_render_direction_and_pose_without_mutating_authority() {
    // Arrange
    let (mut renderer, authority) = scene();
    // Act
    let samples: Vec<_> = [1_250, 1_750, 2_500]
        .into_iter()
        .map(|time| {
            let mut view = vec![authority.clone()];
            let positions = renderer.project("map", &mut view, time);
            (positions[0], view[0].direction, view[0].state)
        })
        .collect();
    // Assert
    assert_eq!(
        samples,
        vec![
            (RemoteMotionPoint { x: 50.0, y: 0.0 }, 6, 2),
            (RemoteMotionPoint { x: 100.0, y: 25.0 }, 0, 2),
            (RemoteMotionPoint { x: 100.0, y: 100.0 }, 0, 1)
        ]
    );
    assert_eq!(
        (
            authority.x,
            authority.y,
            authority.direction,
            authority.state
        ),
        (0, 0, 6, 2)
    );
}

#[test]
fn late_join_uses_the_original_local_clock_anchor_not_receive_time() {
    // Arrange
    let (mut renderer, entity) = scene();
    let mut view = vec![entity];
    // Act
    let positions = renderer.project("map", &mut view, 1_750);
    // Assert
    assert_eq!(positions[0], RemoteMotionPoint { x: 100.0, y: 25.0 });
    assert_eq!(view[0].direction, 0);
}

#[test]
fn authoritative_attack_death_sit_and_vending_override_old_route() {
    for (state, kind, on_sale) in [
        (7, "pet", false),
        (7, "player", false),
        (8, "pet", false),
        (8, "player", false),
        (2, "corpse", false),
        (3, "player", false),
        (2, "player", true),
    ] {
        // Arrange
        let (mut renderer, mut entity) = scene();
        entity.state = state;
        entity.kind = kind.into();
        entity.on_sale = on_sale;
        entity.x = 40;
        entity.y = 50;
        let mut view = vec![entity];
        // Act
        let positions = renderer.project("map", &mut view, 1_750);
        // Assert
        assert_eq!(positions[0], RemoteMotionPoint { x: 40.0, y: 50.0 });
        assert_eq!(view[0].state, state);
        assert_eq!(view[0].direction, 6);
        assert!(renderer.planned.is_empty());
    }
}

#[test]
fn mounted_route_arrival_chooses_mounted_standing() {
    // Arrange
    let (mut renderer, entity) = standing_player_scene();
    let mut mounted = plan();
    mounted.actor_id = entity.id.clone();
    mounted.movement_id = 3;
    mounted.mounted = true;
    renderer.apply_plan(mounted, 1_000);
    let mut view = vec![entity];
    // Act
    renderer.project("map", &mut view, 2_500);
    // Assert
    assert_eq!(view[0].state, 4);
}

#[test]
fn mounted_typed_plan_runs_a_remote_player_from_a_stale_stand_snapshot() {
    // Arrange
    let (mut renderer, entity) = standing_player_scene();
    let mut mounted = plan();
    mounted.actor_id = entity.id.clone();
    mounted.movement_id = 3;
    mounted.mounted = true;
    renderer.apply_plan(mounted, 1_000);
    let mut view = vec![entity];

    // Act
    let positions = renderer.project("map", &mut view, 1_250);

    // Assert
    assert_eq!(positions[0], RemoteMotionPoint { x: 50.0, y: 0.0 });
    assert_eq!(view[0].state, 5);
}

#[test]
fn duplicate_and_older_plans_cannot_replace_an_active_remote_track() {
    // Arrange
    let (mut renderer, entity) = scene();
    let mut duplicate = plan();
    duplicate.waypoints = vec![(20, 200)];
    let mut older = duplicate.clone();
    older.movement_id = 1;
    renderer.apply_plan(duplicate, 1_500);
    renderer.apply_plan(older, 1_500);
    let mut view = vec![entity];

    // Act
    let positions = renderer.project("map", &mut view, 1_750);

    // Assert: both refused plans leave the original route and clock intact.
    assert_eq!(positions[0], RemoteMotionPoint { x: 100.0, y: 25.0 });
    assert_eq!(renderer.planned["pet"].track.movement_id(), 2);
}

#[test]
fn speed_reaffirm_keeps_peer_pose_continuous_and_dedupes_team_relay() {
    // Arrange: the source peer is midway through one server-owned route.
    let (mut renderer, entity) = standing_player_scene();
    let mut slower = plan();
    slower.actor_id = entity.id.clone();
    slower.movement_id = 3;
    slower.speed = 2;
    slower.source = MotionPlanSource::Assistant;
    renderer.apply_plan(slower.clone(), 1_000);
    let event = ActorRunReaffirmed {
        movement_id: slower.movement_id,
        reaffirm_seq: 1,
        actor_id: entity.id.clone(),
        map_id: "map".into(),
        server_time_ms: 1_500,
        x: 50,
        y: 0,
        dest_x: 100,
        dest_y: 100,
        speed: 4,
        run_id: 0,
        assistant_runtime_revision: 0,
    };
    let before = renderer.project("map", &mut [entity.clone()], 1_500)[0];

    // Act
    let accepted = renderer.apply_reaffirm(&event, 1_500);
    let duplicate = renderer.apply_reaffirm(&event, 1_750);
    let at_boundary = renderer.project("map", &mut [entity.clone()], 1_500)[0];
    let later = renderer.project("map", &mut [entity], 2_000)[0];

    // Assert
    assert!(accepted);
    assert!(!duplicate);
    assert_eq!(before, RemoteMotionPoint { x: 50.0, y: 0.0 });
    assert_eq!(at_boundary, before);
    assert_eq!(later, RemoteMotionPoint { x: 100.0, y: 25.0 });
    assert_eq!(
        renderer.planned["entity/player/peer"].track.movement_id(),
        3
    );
}

#[test]
fn old_stop_does_not_replace_new_plan_and_current_stop_does_not_lerp_back() {
    // Arrange
    let (mut renderer, mut entity) = scene();
    let mut stop = ActorMotionStopped {
        movement_id: 1,
        actor_id: "pet".into(),
        map_id: "map".into(),
        server_time_ms: 1_750,
        x: 50,
        y: 50,
        direction: 0,
        reason: MotionStopReason::Arrived,
    };
    // Act
    renderer.apply_stop(&stop, 1_750);
    // Assert
    assert!(renderer.planned.contains_key("pet"));
    stop.movement_id = 2;
    renderer.apply_stop(&stop, 1_750);
    entity.x = 50;
    entity.y = 50;
    entity.state = 1;
    let positions = renderer.project("map", &mut [entity], 1_750);
    assert_eq!(positions[0], RemoteMotionPoint { x: 50.0, y: 50.0 });
    assert!(renderer.planned.is_empty());
}

#[test]
fn map_change_and_departure_remove_routes_and_old_map_plan_is_rejected() {
    // Arrange
    let (mut renderer, entity) = scene();
    // Act
    renderer.project("other", &mut [entity], 1_750);
    renderer.apply_plan(plan(), 1_000);
    // Assert
    assert!(renderer.planned.is_empty());
    renderer.set_map("map");
    renderer.apply_plan(plan(), 1_000);
    renderer.project("map", &mut [], 1_750);
    assert!(renderer.planned.is_empty());
    assert!(renderer.observed.is_empty());
}

fn replacing_plan_from(x: u16, y: u16) -> crate::ActorMotionPlan {
    let mut next = plan();
    next.movement_id = 3;
    next.server_started_at_ms = 1_500;
    next.from_x = x;
    next.from_y = y;
    next.waypoints = vec![(x + 200, y)];
    next
}

#[test]
fn a_replacing_plan_that_starts_nearby_fades_in_from_the_drawn_position() {
    // Arrange: the pet is drawn mid-route when a new plan starts 40 px away.
    let (mut renderer, entity) = scene();
    let drawn = renderer.project("map", &mut [entity.clone()], 1_500)[0];
    let next = replacing_plan_from(drawn.x.round() as u16 + 40, drawn.y.round() as u16);
    let start = RemoteMotionPoint {
        x: f32::from(next.from_x),
        y: f32::from(next.from_y),
    };

    // Act
    renderer.apply_plan_blended(next, 1_500, 1_500);
    let at_arrival = renderer.project("map", &mut [entity.clone()], 1_500)[0];
    let settled = renderer.project("map", &mut [entity.clone()], 1_500 + 400)[0];
    let unblended = renderer.planned["pet"].track.sample(1_900).position;

    // Assert: no jump when the plan arrives, the plan's own path once faded.
    assert!((at_arrival.x - drawn.x).abs() < 0.01 && (at_arrival.y - drawn.y).abs() < 0.01);
    assert_ne!(at_arrival, start);
    assert_eq!(settled, unblended);
}

#[test]
fn a_replanned_stop_and_its_new_plan_do_not_move_the_drawn_actor() {
    // Arrange: latency and jitter draw the pet 20 px past the server's
    // replanning point when the stop and the new plan arrive together.
    let (mut renderer, entity) = scene();
    let drawn = renderer.project("map", &mut [entity.clone()], 1_400)[0];
    let (x, y) = (drawn.x.round() as u16 - 20, drawn.y.round() as u16);
    let stop = ActorMotionStopped {
        movement_id: 2,
        actor_id: "pet".into(),
        map_id: "map".into(),
        server_time_ms: 1_300,
        x,
        y,
        direction: 6,
        reason: MotionStopReason::Replanned,
    };

    // Act
    renderer.apply_stop(&stop, 1_400);
    renderer.apply_plan_blended(replacing_plan_from(x, y), 1_400, 1_400);
    let after = renderer.project("map", &mut [entity], 1_400)[0];

    // Assert
    assert!((after.x - drawn.x).abs() < 0.01 && (after.y - drawn.y).abs() < 0.01);
}

#[test]
fn a_replacing_plan_that_starts_far_away_still_snaps() {
    // Arrange: a correction far beyond the blend range.
    let (mut renderer, entity) = scene();
    let drawn = renderer.project("map", &mut [entity.clone()], 1_500)[0];
    let next = replacing_plan_from(drawn.x.round() as u16 + 300, drawn.y.round() as u16);
    let start = RemoteMotionPoint {
        x: f32::from(next.from_x),
        y: f32::from(next.from_y),
    };

    // Act
    renderer.apply_plan_blended(next, 1_500, 1_500);
    let at_arrival = renderer.project("map", &mut [entity.clone()], 1_500)[0];

    // Assert
    assert_eq!(at_arrival, start);
}
