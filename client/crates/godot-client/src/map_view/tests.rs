use glam::{IVec2, Vec2};
use xlqy_core::RemoteMotionPoint;

use super::geometry::{MAX_ZOOM, PHONE_WORLD_SCALE};
use super::markers::locked_target_ground_position;
use super::{
    follow_camera, hero_draw_pos, map_report, view_geometry, HeroMotionStats, MapDrawStats,
};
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

#[test]
fn the_phone_world_scale_draws_the_default_view_a_quarter_smaller() {
    // Arrange: the 1280x576 canvas of a 20:9 phone at the default 70% zoom.
    let follow = Vec2::new(6_000.0, 4_000.0);

    // Act
    let view = view_geometry(1_280.0, 576.0, 0.7, follow, 12_800.0, 9_600.0);

    // Assert: 1.6 crop-to-fill x 0.75 x 0.7 = 0.84 screen px per world px.
    assert!(close(view.scale, 1.6 * PHONE_WORLD_SCALE * 0.7));
    assert!(close(view.half_w * 2.0, 1_280.0 / 0.84));
    assert!(close(view.half_h * 2.0, 576.0 / 0.84));
}

#[test]
fn a_tap_maps_back_to_the_world_point_drawn_under_it_at_every_zoom() {
    // Arrange: an actor near the camera, drawn at several zooms.
    let follow = Vec2::new(3_000.0, 2_000.0);
    let actor = Vec2::new(3_123.0, 1_911.0);

    for zoom in [0.5, 0.7, 1.0, 1.6, 2.0] {
        let view = view_geometry(1_280.0, 576.0, zoom, follow, 12_800.0, 9_600.0);

        // Act
        let screen = view.world_to_screen(1_280.0, 576.0, actor);
        let back = view.screen_to_world(1_280.0, 576.0, screen);

        // Assert
        assert!(
            close(back.x, actor.x) && close(back.y, actor.y),
            "zoom {zoom}: {back}"
        );
    }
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

/// A hero halfway between two 40 ms movement ticks, walking east.
fn walker_mid_tick() -> crate::Walker {
    let mut walker = crate::Walker::default();
    walker.have_pos = true;
    walker.prev_tick_pos = Vec2::new(100.0, 100.0);
    walker.pos = Vec2::new(110.0, 100.0);
    walker.tick_carry = 0.02;
    walker.tick_interpolating = true;
    walker
}

#[test]
fn the_hero_is_drawn_between_movement_ticks() {
    // Arrange
    let walker = walker_mid_tick();

    // Act
    let drawn = hero_draw_pos(&walker, &ui::WorldSnapshot::default());

    // Assert: not the tick position (110, 100) it jumps to every 40 ms.
    assert_eq!(drawn, Vec2::new(105.0, 100.0));
}

#[test]
fn without_smooth_scroll_the_camera_sits_on_the_drawn_hero() {
    // Arrange
    let mut walker = walker_mid_tick();
    walker.smooth_camera = Vec2::new(104.0, 100.0);
    walker.smooth_camera_ready = true;
    let drawn = hero_draw_pos(&walker, &ui::WorldSnapshot::default());

    // Act
    follow_camera(&mut walker, Vec2::new(110.0, 100.0), drawn, false, 0.016);

    // Assert
    assert_eq!(walker.smooth_camera, Vec2::new(105.0, 100.0));
    assert_eq!(walker.camera, Vec2::new(110.0, 100.0));
}

#[test]
fn the_camera_snaps_to_the_hero_after_a_long_jump() {
    // Arrange: a portal moved the hero 1000 px.
    let mut walker = crate::Walker::default();
    walker.smooth_camera = Vec2::ZERO;
    walker.smooth_camera_ready = true;
    let drawn = Vec2::new(1_000.0, 0.0);

    // Act
    follow_camera(&mut walker, drawn, drawn, true, 0.016);

    // Assert
    assert_eq!(walker.smooth_camera, drawn);
}

#[test]
fn a_hero_that_moves_only_on_ticks_counts_frozen_frames() {
    // Arrange: 60 Hz frames, position advancing every 40 ms (2-3-2-3 cadence).
    let mut stats = HeroMotionStats::default();
    let ticks = [0.0, 0.0, 8.0, 8.0, 8.0, 16.0, 16.0, 24.0];

    // Act
    for x in ticks {
        stats.observe(true, Vec2::new(x, 0.0));
    }

    // Assert
    assert_eq!((stats.moving_frames, stats.frozen_frames), (7, 4));
}

#[test]
fn standing_still_is_not_judder() {
    // Arrange
    let mut stats = HeroMotionStats::default();

    // Act
    for _ in 0..5 {
        stats.observe(false, Vec2::new(10.0, 10.0));
    }

    // Assert
    assert_eq!((stats.moving_frames, stats.frozen_frames), (0, 0));
}

#[test]
fn the_map_search_lists_each_friendly_npc_once() {
    // Arrange: a vendor placed twice and a monster spawn.
    let placement = |name: &str, x, behavior| xlqy_core::MapNpcPlacement {
        name: name.into(),
        x,
        y: 100,
        behavior,
    };
    let grid = crate::MapGrid {
        npc_placements: vec![
            placement("小贩", 10, xlqy_core::MapNpcBehavior::Friendly),
            placement("野狼", 20, xlqy_core::MapNpcBehavior::ActiveEnemy),
            placement("小贩", 30, xlqy_core::MapNpcBehavior::Friendly),
        ],
        ..Default::default()
    };

    // Act
    let rows =
        crate::mobile_snapshot_impl::build_minimap_npcs(&ui::WorldSnapshot::default(), &grid);

    // Assert: the source search list keeps the first placement of each name.
    let names: Vec<(String, i64)> = rows
        .iter()
        .map(|row| {
            (
                row["name"].as_str().unwrap().to_owned(),
                row["x"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(names, [("小贩".to_owned(), 10)]);
}

#[test]
fn a_stage_clear_plays_the_shared_fireworks_show() {
    // Arrange
    let mut player = xlqy_core::fireworks::FireworksPlayer::default();
    let cleared = xlqy_core::stage_clear::StageCleared {
        stage: 1,
        stages: 10,
        title: "通天塔第1层通关".into(),
        ..Default::default()
    };
    player.receive(
        [xlqy_core::fireworks::FireworksEvent::Cleared(cleared)],
        10.0,
    );

    // Act: one second into the show, and long after it.
    let playing = crate::fireworks::report(&player, 11.0);
    let over = crate::fireworks::report(&player, 60.0);

    // Assert
    assert_eq!(playing["playing"], true);
    assert_eq!(playing["title"], "通天塔第1层通关");
    assert!(playing["sparks"].as_u64().unwrap() > 6);
    assert_eq!(over["playing"], false);
}
