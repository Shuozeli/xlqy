//! Parity review M5: source `KmNpc::OnRun` reports a position only on
//! reaching a path point, never on a periodic timer between points.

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
fn mid_segment_run_sends_no_checkpoint_even_after_a_long_interval() {
    // Arrange
    let mut app = walk_app(Walker::from(xlqy_movement::Walker {
        pos: Vec2::ZERO,
        target: Some(Vec2::new(200.0, 0.0)),
        route_destination: Some(Vec2::new(200.0, 0.0)),
        last_server: Vec2::ZERO,
        last_sent: Vec2::ZERO,
        facing: Vec2::X,
        moving: true,
        run_active: true,
        checkpoint_elapsed: 5.0,
        ..Default::default()
    }));

    // Act
    app.update();

    // Assert
    let walker = app.world().resource::<Walker>();
    assert!(walker.pos.x > 0.0);
    assert_eq!(walker.last_sent, Vec2::ZERO);
    assert_eq!(walker.checkpoint_elapsed, 5.0);
}

#[test]
fn reaching_an_intermediate_waypoint_sends_its_checkpoint() {
    // Arrange
    let mut app = walk_app(Walker::from(xlqy_movement::Walker {
        pos: Vec2::ZERO,
        target: Some(Vec2::new(1.0, 0.0)),
        waypoints: vec![Vec2::new(1.0, 10.0)],
        route_destination: Some(Vec2::new(1.0, 10.0)),
        last_server: Vec2::ZERO,
        last_sent: Vec2::ZERO,
        facing: Vec2::X,
        moving: true,
        run_active: true,
        checkpoint_elapsed: 5.0,
        ..Default::default()
    }));

    // Act
    app.update();

    // Assert
    let walker = app.world().resource::<Walker>();
    assert_eq!(walker.last_sent, Vec2::new(1.0, 0.0));
    assert_eq!(walker.checkpoint_elapsed, 0.0);
}
