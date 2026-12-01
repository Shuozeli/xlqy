//! Source `KmNpc::DoRun` while already in `NPC_RUN` only updates
//! `m_DestX/Y`; `KmNpc::OnRun` re-finds the path synchronously at the next
//! waypoint and keeps calling `NextFrame`. A ground re-click (or a held-button
//! follow repeat) must therefore never show a single stand frame.

use crate::{Actions, MapGrid, RenderTimeline, Walker};
use bevy::prelude::*;

fn walk_app(walker: Walker) -> App {
    let mut timeline = RenderTimeline::new(true);
    timeline.delta = std::time::Duration::from_millis(40);
    let mut app = App::new();
    app.insert_resource(timeline)
        .insert_resource(walker)
        .init_resource::<Actions>()
        .init_resource::<MapGrid>()
        .add_systems(Update, crate::walk_system);
    app
}

#[test]
fn deferred_retarget_at_waypoint_keeps_the_run_pose_while_the_path_is_pending() {
    // Arrange: a re-click was deferred to the next nonterminal waypoint.
    let mut app = walk_app(Walker::from(xlqy_movement::Walker {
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
    }));

    // Act: reach the waypoint (issues the re-path) and hold for the reply.
    app.update();
    app.update();

    // Assert
    let walker = app.world().resource::<Walker>();
    assert!(walker.path_waiting);
    assert!(walker.run_active);
    assert!(walker.moving, "no stand frame between retargeted paths");
}

#[test]
fn reclick_while_waiting_for_a_path_retargets_without_a_stand() {
    // Arrange: running, held at a waypoint for the asynchronous path reply.
    let mut walker = Walker::from(xlqy_movement::Walker {
        pos: Vec2::new(64.0, 48.0),
        route_destination: Some(Vec2::new(320.0, 48.0)),
        path_waiting: true,
        last_map: "test-map".into(),
        run_active: true,
        moving: true,
        ..Default::default()
    });

    // Act: a second ground click (or a held-button follow repeat).
    crate::request_walk_path(&mut walker, Vec2::new(480.0, 240.0));

    // Assert: still NPC_RUN, waiting on a path to the newest destination.
    assert!(walker.run_active);
    assert!(walker.moving);
    assert!(walker.path_waiting);
    assert_eq!(walker.route_destination, Some(Vec2::new(480.0, 240.0)));
    assert!(walker.pending_source_destination.is_none());
}
