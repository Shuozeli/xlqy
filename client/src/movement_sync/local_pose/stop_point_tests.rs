//! A pending interaction that fires between source waypoints reports the stop
//! point before DoStand: the server validates talk range from its last
//! accepted checkpoint (杭州城 second 活动大使 and 欧冶子 refused a click from a
//! distance with "距离过远" while the client stood inside the rectangle).

use crate::{Actions, MapGrid, QueuedAction, RenderTimeline, Walker};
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

fn mid_segment_talk(pos: Vec2) -> Walker {
    Walker::from(xlqy_movement::Walker {
        pos,
        target: Some(Vec2::new(500.0, 0.0)),
        route_destination: Some(Vec2::new(500.0, 0.0)),
        pending: Some(("talk".into(), "npc-ambassador".into(), 0)),
        pending_target: Some(Vec2::new(300.0, 0.0)),
        last_server: Vec2::ZERO,
        last_sent: Vec2::ZERO,
        facing: Vec2::X,
        moving: true,
        run_active: true,
        ..Default::default()
    })
}

#[test]
fn a_talk_that_fires_between_waypoints_reports_the_stop_point_first() {
    // Arrange: 110.4 px past the last reported waypoint, inside 200x100.
    let mut app = walk_app(mid_segment_talk(Vec2::new(110.4, 0.0)));

    // Act
    app.update();

    // Assert
    let walker = app.world().resource::<Walker>();
    assert_eq!(walker.last_sent, Vec2::new(110.0, 0.0), "stop checkpoint");
    assert_eq!(walker.pos, walker.last_sent, "stands on the reported point");
    assert!(!walker.run_active);
    assert!(walker.pending.is_none());
    assert!(matches!(
        app.world().resource::<Actions>().0.as_slice(),
        [QueuedAction::Routed(action, id, 0)] if action == "talk" && id == "npc-ambassador"
    ));
}

#[test]
fn a_talk_waits_until_the_reported_coordinate_is_inside_the_rectangle() {
    // Arrange: 199.6 px from the NPC, but the reported 100 is 200 px away,
    // the first column the server refuses.
    let mut app = walk_app(mid_segment_talk(Vec2::new(100.4, 0.0)));

    // Act
    app.update();

    // Assert
    let walker = app.world().resource::<Walker>();
    assert!(walker.run_active, "keeps running toward the NPC");
    assert!(walker.pending.is_some());
    assert_eq!(walker.last_sent, Vec2::ZERO, "no stop checkpoint yet");
    assert!(app.world().resource::<Actions>().0.is_empty());
}

#[test]
fn clicking_an_npc_in_range_while_running_reports_the_stop_point() {
    // Arrange
    let mut walker = mid_segment_talk(Vec2::new(150.2, 0.0));
    walker.pending = None;
    walker.pending_target = None;
    let mut actions = Actions::default();

    // Act
    crate::movement_sync::interact_or_request_approach(
        &mut walker,
        &mut actions,
        "talk",
        "npc-ouyezi",
        Vec2::new(300.0, 0.0),
    );

    // Assert
    assert_eq!(walker.last_sent, Vec2::new(150.0, 0.0));
    assert!(!walker.run_active);
    assert!(matches!(
        actions.0.as_slice(),
        [QueuedAction::Routed(action, id, 0)] if action == "talk" && id == "npc-ouyezi"
    ));
}
