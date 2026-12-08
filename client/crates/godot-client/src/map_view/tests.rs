use glam::{IVec2, Vec2};
use xlqy_core::RemoteMotionPoint;

use super::geometry::MAX_ZOOM;
use super::markers::locked_target_ground_position;
use super::{map_report, view_geometry, MapDrawStats};
use crate::object_clock::{object_sprite, ObjectClocks, Window};
use crate::ui;

const PHONE_W: f32 = 2400.0;
const PHONE_H: f32 = 1080.0;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn a_large_map_keeps_the_zoom_and_stops_the_camera_at_the_edge() {
    // Arrange: hero in the top-left corner of a 12800x9600 map.
    let follow = Vec2::new(10.0, 10.0);

    // Act
    let view = view_geometry(PHONE_W, PHONE_H, 1.0, follow, 12_800.0, 9_600.0);

    // Assert: 800x360 world pixels, view top-left pinned at (0, 0).
    assert!(close(view.zoom, 1.0));
    assert!(close(view.cam.x - view.half_w, 0.0));
    assert!(close(view.cam.y - view.half_h, 0.0));
}

#[test]
fn a_map_narrower_than_the_view_zooms_in_until_it_fills_the_screen() {
    // Arrange: zoomed out to 1600 world pixels wide on a 1200-wide map.
    let follow = Vec2::new(900.0, 1_000.0);

    // Act
    let view = view_geometry(PHONE_W, PHONE_H, 0.5, follow, 1_200.0, 2_000.0);

    // Assert: exactly the map width is visible, so no edge shows.
    assert!(close(view.half_w * 2.0, 1_200.0));
    assert!(close(view.cam.x, 600.0));
    assert!(view.zoom > 0.5);
}

#[test]
fn a_map_smaller_than_the_closest_zoom_anchors_at_its_top_left() {
    // Arrange
    let follow = Vec2::new(250.0, 80.0);

    // Act
    let view = view_geometry(PHONE_W, PHONE_H, 1.0, follow, 300.0, 100.0);

    // Assert: source `KmMap::MoveTo` clamps the top-left to 0.
    assert!(close(view.zoom, MAX_ZOOM));
    assert!(close(view.cam.x - view.half_w, 0.0));
    assert!(close(view.cam.y - view.half_h, 0.0));
}

#[test]
fn without_a_map_the_camera_follows_the_point() {
    // Arrange
    let follow = Vec2::new(321.0, 654.0);

    // Act
    let view = view_geometry(PHONE_W, PHONE_H, 3.0, follow, 0.0, 0.0);

    // Assert
    assert_eq!(view.cam, follow);
    assert!(close(view.zoom, MAX_ZOOM));
}

fn world_with(entity: xlqy_core::Entity) -> ui::WorldSnapshot {
    ui::WorldSnapshot {
        entities: vec![entity],
        ..Default::default()
    }
}

#[test]
fn the_target_ring_sits_under_a_living_target_at_its_lift() {
    // Arrange
    let world = world_with(xlqy_core::Entity {
        id: "monster/1".into(),
        kind: "enemy".into(),
        x: 100,
        y: 200,
        ..Default::default()
    });
    let positions = [RemoteMotionPoint { x: 110.0, y: 210.0 }];

    // Act
    let point = locked_target_ground_position(&world, &positions, &[-30], Some("monster/1"));

    // Assert
    assert_eq!(point, Some(Vec2::new(110.0, 180.0)));
}

#[test]
fn the_target_ring_is_hidden_for_a_corpse() {
    // Arrange
    let world = world_with(xlqy_core::Entity {
        id: "monster/1".into(),
        kind: "enemy".into(),
        state: 8,
        ..Default::default()
    });

    // Act
    let point = locked_target_ground_position(&world, &[], &[], Some("monster/1"));

    // Assert
    assert_eq!(point, None);
}

#[test]
fn animated_objects_step_on_the_forty_millisecond_source_tick() {
    // Arrange: 4 frames, interval 3 -> one frame per (3 + 2) ticks = 200 ms.
    let objects = [xlqy_core::MapSceneObject {
        sprite: "/png/source/image/动画/蝴蝶/002_f000.png".into(),
        x: 400,
        y: 300,
        x1: 300,
        y1: 200,
        x2: 500,
        y2: 400,
        frame_count: 4,
        frame_interval: 3,
        ..Default::default()
    }];
    let window =
        Window::new(IVec2::ZERO, Vec2::new(12_800.0, 9_600.0)).with_canvas(Vec2::new(800.0, 600.0));
    let mut clocks = ObjectClocks::default();
    clocks.advance("杭州城", &[], &objects, window, 0.0);

    // Act: 160 ms, then 200 ms of 40 ms frames.
    let mut frames = Vec::new();
    for ticks in [4, 5] {
        for _ in 0..ticks {
            clocks.advance("杭州城", &[], &objects, window, 0.04);
        }
        frames.push(object_sprite(&objects[0], clocks.frame(false, 0)));
    }

    // Assert
    assert_eq!(
        frames,
        [
            "/png/source/image/动画/蝴蝶/002_f000.png",
            "/png/source/image/动画/蝴蝶/002_f001.png",
        ]
    );
}

#[test]
fn the_map_report_counts_what_the_frame_drew() {
    // Arrange: one tile still loading, one object whose image failed.
    let stats = MapDrawStats {
        tiles_expected: 12,
        tiles_drawn: 11,
        tiles_failed: 0,
        objects_visible: 7,
        objects_drawn: 6,
        objects_failed: 1,
    };

    // Act
    let missing = ["/png/source/image/x_f000.png".to_owned()];
    let report = map_report("杭州城", false, stats, (40, 2, 1), &missing);

    // Assert
    assert_eq!(report["background"]["loaded"], 11);
    assert_eq!(report["background"]["loading"], 1);
    assert_eq!(report["objects"]["failed"], 1);
    assert_eq!(report["textures"]["failed"], 1);
    assert_eq!(
        report["textures"]["failed_keys"][0],
        "/png/source/image/x_f000.png"
    );
}
