//! A click whose route has no way (source FindPath failure) leaves the hero
//! standing, as in the source, and the chat says why (found on the Pixel
//! 10a: a hero the server repaired into a pocket sealed by a standing NPC).

use bevy::prelude::*;
use xlqy_core::navigation::source_path::{ObstacleClass, SourceObstacleGrid};
use xlqy_core::WorldSnapshot;

use super::walk_system::report_unreachable_route;
use crate::{Actions, MapGrid, RenderTimeline, Walker};

const MAP: &str = "test-map";

fn centre(col: u16, row: u16) -> Vec2 {
    Vec2::new(f32::from(col * 64 + 32), f32::from(row * 32 + 16))
}

/// A 6x3 grid with cell (0, 0) walled in by its three neighbours.
fn sealed_grid() -> MapGrid {
    let mut classes = vec![ObstacleClass::Passable; 18];
    for index in [1, 6, 7] {
        classes[index] = ObstacleClass::MapObstacle;
    }
    MapGrid {
        loaded_for: MAP.into(),
        cell_w: 64.0,
        cell_h: 32.0,
        obstacles: SourceObstacleGrid::from_classes(6, 3, classes),
        ..Default::default()
    }
}

fn walker_at(pos: Vec2) -> Walker {
    Walker::from(xlqy_movement::Walker {
        pos,
        have_pos: true,
        last_sent: pos,
        last_server: pos,
        last_map: MAP.into(),
        ..Default::default()
    })
}

#[test]
fn a_click_with_no_way_out_is_reported_not_ignored() {
    // Arrange
    let mut walker = walker_at(centre(0, 0));
    crate::request_walk_path(&mut walker, centre(5, 2));
    let mut timeline = RenderTimeline::new(true);
    timeline.delta = std::time::Duration::from_millis(40);
    let mut app = App::new();
    app.insert_resource(timeline)
        .insert_resource(walker)
        .insert_resource(sealed_grid())
        .init_resource::<Actions>()
        .add_systems(Update, crate::walk_system);

    // Act
    app.update();

    // Assert: no Run, and the walk system consumed the unreachable route.
    let walker = app.world().resource::<Walker>();
    assert!(!walker.run_active);
    assert!(!walker.route_unreachable);
    assert!(walker.unreachable_reported_ms.is_some());
}

#[test]
fn an_unreachable_route_puts_a_system_line_in_the_chat() {
    // Arrange
    let mut walker = xlqy_movement::Walker {
        route_unreachable: true,
        ..Default::default()
    };
    let mut world = WorldSnapshot::default();

    // Act
    let reported = report_unreachable_route(&mut walker, 5_000, Some(&mut world));

    // Assert
    assert!(reported);
    assert_eq!(
        world.chat_log.last().map(|line| line.text.as_str()),
        Some(xlqy_core::tr!("无法到达目标位置"))
    );
}
