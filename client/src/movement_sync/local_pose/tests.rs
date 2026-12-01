use super::reconcile_run_pose;
use crate::{Actions, MapGrid, RenderTimeline, Walker};
use bevy::prelude::*;
use xlqy_core::{ActorMotionPlan, ActorMotionTrack, MotionPlanSource};

fn assistant_route() -> ActorMotionTrack {
    ActorMotionTrack::new(
        ActorMotionPlan {
            movement_id: 9,
            actor_id: "entity/player/hero".into(),
            map_id: "test-map".into(),
            server_started_at_ms: 1_000,
            from_x: 100,
            from_y: 100,
            waypoints: vec![(300, 100)],
            speed: 4,
            direction: 6,
            mounted: false,
            source: MotionPlanSource::Assistant,
            run_id: 3,
            assistant_runtime_revision: 1,
            requested_destination: Some((300, 100)),
        },
        1_000,
    )
    .unwrap()
}

fn seated() -> Walker {
    Walker::from(xlqy_movement::Walker {
        act: "打坐".into(),
        act_started_at: 4.0,
        act_until: f64::INFINITY,
        ..Default::default()
    })
}

#[test]
fn accepted_run_clears_persistent_sitting_pose_and_clock() {
    // Arrange
    let mut walker = seated();
    walker.run_active = true;
    // Act
    reconcile_run_pose(&mut walker);
    // Assert
    assert!(walker.act.is_empty());
    assert_eq!(walker.act_started_at, 0.0);
    assert_eq!(walker.act_until, 0.0);
}

#[test]
fn pending_or_failed_route_does_not_pretend_movement_began() {
    // Arrange
    let mut walker = seated();
    walker.path_waiting = true;
    // Act
    reconcile_run_pose(&mut walker);
    // Assert
    assert_eq!(walker.act, "打坐");
    assert!(walker.act_until.is_infinite());
}

#[test]
fn server_authored_moving_track_also_cancels_sitting() {
    // Arrange
    let mut walker = seated();
    walker.moving = true;
    // Act
    reconcile_run_pose(&mut walker);
    // Assert
    assert!(walker.act.is_empty());
}

#[test]
fn unrelated_attack_policy_is_not_replaced_by_sitting_fix() {
    // Arrange
    let mut walker = Walker::from(xlqy_movement::Walker {
        act: "攻01".into(),
        act_until: 10.0,
        run_active: true,
        ..Default::default()
    });
    // Act
    reconcile_run_pose(&mut walker);
    // Assert
    assert_eq!(walker.act, "攻01");
    assert_eq!(walker.act_until, 10.0);
}

#[test]
fn delayed_sit_presentation_cannot_override_an_active_run() {
    // Arrange: a pending sit callback was consumed while Run was in progress.
    let mut walker = seated();
    walker.run_active = true;
    walker.moving = true;
    // Act
    reconcile_run_pose(&mut walker);
    // Assert
    assert!(walker.act.is_empty());
}

#[test]
fn repeated_sit_without_movement_remains_seated_like_source_sitdown() {
    // Arrange
    let mut walker = seated();
    // Act
    reconcile_run_pose(&mut walker);
    // Assert
    assert_eq!(walker.act, "打坐");
    assert_eq!(walker.act_started_at, 4.0);
}

#[test]
fn intermediate_waypoint_keeps_run_pose_and_faces_the_next_segment() {
    // Arrange: the first source waypoint is close enough to complete in this
    // frame, while one more waypoint remains on a ninety-degree turn.
    let mut timeline = RenderTimeline::new(true);
    timeline.delta = std::time::Duration::from_millis(40);
    let mut app = App::new();
    app.insert_resource(timeline)
        .insert_resource(Walker::from(xlqy_movement::Walker {
            pos: Vec2::ZERO,
            target: Some(Vec2::new(1.0, 0.0)),
            waypoints: vec![Vec2::new(1.0, 10.0)],
            route_destination: Some(Vec2::new(1.0, 10.0)),
            last_server: Vec2::ZERO,
            last_sent: Vec2::ZERO,
            facing: Vec2::X,
            moving: true,
            run_active: true,
            ..Default::default()
        }))
        .init_resource::<Actions>()
        .init_resource::<MapGrid>()
        .add_systems(Update, crate::walk_system);

    // Act: run the real local movement system across the waypoint boundary.
    app.update();

    // Assert: source OnRun remains in NPC_RUN until the final waypoint, and
    // the render pose immediately follows the new segment direction.
    let walker = app.world().resource::<Walker>();
    assert!(walker.run_active);
    assert!(walker.moving);
    assert_eq!(walker.pos, Vec2::new(1.0, 0.0));
    assert_eq!(walker.target, Some(Vec2::new(1.0, 10.0)));
    assert_eq!(walker.facing, Vec2::Y);
}

#[test]
fn ground_click_during_assistant_run_keeps_the_current_motion_until_server_replans() {
    // Arrange: the visible assistant route has passed its first sampled point.
    let old_route = assistant_route();
    let mut walker = Walker::from(xlqy_movement::Walker {
        pos: Vec2::new(200.0, 100.0),
        last_map: "test-map".into(),
        moving: true,
        server_motion: Some(old_route.clone()),
        ..Default::default()
    });

    // Act: source DoRun changes its destination without ending NPC_RUN.
    crate::request_walk_path(&mut walker, Vec2::new(300.0, 300.0));

    // Assert: the old authoritative segment remains visible until its next
    // waypoint, and a local path fetch cannot replace it early.
    assert_eq!(walker.server_motion, Some(old_route));
    assert_eq!(
        walker.last_navigation_request,
        Some(Vec2::new(300.0, 300.0))
    );
    assert_eq!(walker.pos, Vec2::new(200.0, 100.0));
    assert!(!walker.path_waiting);
    assert!(walker.route_destination.is_none());
    assert!(walker.target.is_none());
}

#[test]
fn ground_click_does_not_freeze_the_assistant_motion_sample() {
    // Arrange
    let mut timeline = RenderTimeline::new(true);
    timeline.now = std::time::Duration::from_millis(1_750);
    timeline.delta = std::time::Duration::from_millis(250);
    let mut app = App::new();
    app.insert_resource(timeline)
        .insert_resource(Walker::from(xlqy_movement::Walker {
            pos: Vec2::new(200.0, 100.0),
            last_map: "test-map".into(),
            moving: true,
            server_motion: Some(assistant_route()),
            ..Default::default()
        }))
        .init_resource::<Actions>()
        .init_resource::<MapGrid>()
        .add_systems(Update, crate::walk_system);

    // Act: click a different destination, then render the still active leg.
    crate::request_walk_path(
        &mut app.world_mut().resource_mut::<Walker>(),
        Vec2::new(300.0, 300.0),
    );
    app.update();

    // Assert: 750 ms into the old x-axis leg is x=250, not a new y-axis path.
    let walker = app.world().resource::<Walker>();
    assert_eq!(walker.pos, Vec2::new(250.0, 100.0));
    assert!(walker.moving);
    assert_eq!(walker.server_motion.as_ref().unwrap().movement_id(), 9);
}

#[test]
fn repeated_ground_dorun_keeps_an_unowned_local_path_until_its_waypoint() {
    // Arrange: the Assistant is running, but this particular source Run was
    // started locally rather than through an ActorMotionPlan. Its next point
    // and old path must survive a later ground click or sampled callback.
    let mut walker = Walker::from(xlqy_movement::Walker {
        pos: Vec2::new(50.0, 100.0),
        target: Some(Vec2::new(100.0, 100.0)),
        waypoints: vec![Vec2::new(200.0, 100.0)],
        route_destination: Some(Vec2::new(200.0, 100.0)),
        run_active: true,
        moving: true,
        last_map: "test-map".into(),
        last_sent: Vec2::new(50.0, 100.0),
        ..Default::default()
    });

    // Act
    crate::request_walk_path(&mut walker, Vec2::new(300.0, 100.0));

    // Assert: DoRun updates a deferred destination, not the current route.
    assert!(walker.run_active);
    assert_eq!(walker.target, Some(Vec2::new(100.0, 100.0)));
    assert_eq!(walker.waypoints, vec![Vec2::new(200.0, 100.0)]);
    assert!(!walker.path_waiting);
}

#[test]
fn sampled_owner_dorun_repaths_only_after_nonterminal_local_waypoint() {
    // Arrange: the old source path has one point beyond the near waypoint.
    let mut timeline = RenderTimeline::new(true);
    timeline.delta = std::time::Duration::from_millis(40);
    let mut app = App::new();
    app.insert_resource(timeline)
        .insert_resource(Walker::from(xlqy_movement::Walker {
            pos: Vec2::ZERO,
            target: Some(Vec2::new(1.0, 0.0)),
            waypoints: vec![Vec2::new(10.0, 0.0)],
            route_destination: Some(Vec2::new(10.0, 0.0)),
            pending_source_destination: Some(Vec2::new(20.0, 0.0)),
            last_sent: Vec2::ZERO,
            last_server: Vec2::ZERO,
            last_map: "test-map".into(),
            run_active: true,
            moving: true,
            ..Default::default()
        }))
        .init_resource::<Actions>()
        .init_resource::<MapGrid>()
        .add_systems(Update, crate::walk_system);

    // Act
    app.update();

    // Assert: keep NPC_RUN while the new source path reply is pending.
    let walker = app.world().resource::<Walker>();
    assert_eq!(walker.pos, Vec2::new(1.0, 0.0));
    assert!(walker.run_active);
    assert!(walker.path_waiting);
    assert_eq!(walker.target, None);
    assert_eq!(walker.route_destination, Some(Vec2::new(20.0, 0.0)));
    assert!(walker.waypoints.is_empty());
    assert!(walker.pending_source_destination.is_none());
}

#[test]
fn terminal_local_waypoint_finishes_run_even_if_callback_arrived_late() {
    // Arrange: source DoRun only re-finds a path at a nonterminal waypoint.
    let mut timeline = RenderTimeline::new(true);
    timeline.delta = std::time::Duration::from_millis(40);
    let mut app = App::new();
    app.insert_resource(timeline)
        .insert_resource(Walker::from(xlqy_movement::Walker {
            pos: Vec2::ZERO,
            target: Some(Vec2::new(1.0, 0.0)),
            route_destination: Some(Vec2::new(1.0, 0.0)),
            pending_source_destination: Some(Vec2::new(20.0, 0.0)),
            last_sent: Vec2::ZERO,
            last_server: Vec2::ZERO,
            run_active: true,
            moving: true,
            ..Default::default()
        }))
        .init_resource::<Actions>()
        .init_resource::<MapGrid>()
        .add_systems(Update, crate::walk_system);

    // Act
    app.update();

    // Assert
    let walker = app.world().resource::<Walker>();
    assert!(!walker.run_active);
    assert!(!walker.path_waiting);
    assert!(walker.pending_source_destination.is_none());
}
