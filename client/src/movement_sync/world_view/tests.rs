use bevy::prelude::Vec2;

use super::*;

/// Every 画面缩放 step the settings offer (100% .. 50%).
const STEPS: [f32; 6] = [1.0, 0.9, 0.8, 0.7, 0.6, 0.5];
const BIG_MAP: (f32, f32) = (6_400.0, 4_800.0);

#[test]
fn the_tested_steps_are_the_offered_steps() {
    // Arrange
    let offered = xlqy_core::system_settings::WorldZoom::ALL.map(|step| step.factor());

    // Act
    let tested = STEPS;

    // Assert
    assert_eq!(tested, offered);
}

fn view(zoom: f32) -> WorldView {
    WorldView::for_map(zoom, BIG_MAP.0, BIG_MAP.1)
}

#[test]
fn visible_world_area_grows_by_the_inverse_zoom() {
    for zoom in STEPS {
        // Arrange
        let view = view(zoom);

        // Act
        let half = view.half_extents();

        // Assert
        assert!((half.x - 400.0 / zoom).abs() < 1e-3, "{zoom}: {half}");
        assert!((half.y - 300.0 / zoom).abs() < 1e-3, "{zoom}: {half}");
    }
}

#[test]
fn a_click_maps_to_the_world_point_drawn_under_it_at_every_zoom() {
    for zoom in STEPS {
        // Arrange: a 1600x1200 window (plane scale 2) and a camera mid-map.
        let view = view(zoom);
        let camera = Vec2::new(2_000.0, 1_500.0);
        let world = Vec2::new(2_150.0, 1_420.0);
        let plane_scale = 2.0;
        let drawn = (world - camera) * view.world_scale(plane_scale);

        // Act
        let picked = camera + view.screen_offset_to_world(plane_scale, drawn).unwrap();

        // Assert
        assert!(picked.distance(world) < 1e-3, "{zoom}: {picked} != {world}");
    }
}

#[test]
fn clicks_outside_the_source_plane_reach_no_world_point() {
    // Arrange: a letterboxed 1000x600 window has 100 px bars each side.
    let view = view(0.7);

    // Act
    let in_bar = view.screen_offset_to_world(1.0, Vec2::new(450.0, 0.0));
    let at_edge = view.screen_offset_to_world(1.0, Vec2::new(400.0, 300.0));

    // Assert
    assert_eq!(in_bar, None);
    let edge = at_edge.unwrap();
    assert!((edge.x - 400.0 / 0.7).abs() < 1e-3 && (edge.y - 300.0 / 0.7).abs() < 1e-3);
}

#[test]
fn plane_points_unzoom_so_source_pickers_hit_the_drawn_actor() {
    for zoom in STEPS {
        // Arrange: an actor 200 px right of the camera, drawn at 200*zoom.
        let view = view(zoom);
        let camera = Vec2::new(1_000.0, 1_000.0);
        let actor = Vec2::new(1_200.0, 1_000.0);
        let drawn = view.world_to_plane(actor, camera);

        // Act
        let unzoomed = view.plane_to_unzoomed(drawn);

        // Assert: what the 100% picker computes as `400 + world - camera`.
        let expected = SOURCE_HALF + (actor - camera);
        assert!(unzoomed.distance(expected) < 1e-3, "{zoom}: {unzoomed}");
    }
}

#[test]
fn camera_clamp_never_shows_past_the_map_edge_at_any_zoom() {
    for zoom in STEPS {
        // Arrange
        let view = view(zoom);
        let half = view.half_extents();

        // Act
        let top_left = view.camera_center(Vec2::new(10.0, 10.0), BIG_MAP.0, BIG_MAP.1);
        let bottom_right =
            view.camera_center(Vec2::new(6_390.0, 4_790.0), BIG_MAP.0, BIG_MAP.1);
        let middle = view.camera_center(Vec2::new(3_000.0, 2_000.0), BIG_MAP.0, BIG_MAP.1);

        // Assert
        assert!((top_left - half).length() < 1e-3, "{zoom}: {top_left}");
        let far = Vec2::new(BIG_MAP.0, BIG_MAP.1) - half;
        assert!((bottom_right - far).length() < 1e-3, "{zoom}: {bottom_right}");
        assert_eq!(middle, Vec2::new(3_000.0, 2_000.0));
    }
}

#[test]
fn a_map_smaller_than_the_zoomed_view_zooms_in_just_enough_to_fill_it() {
    // Arrange: 1024x768 is narrower than the 70% view (1143x857).
    let requested = 0.7;

    // Act
    let view = WorldView::for_map(requested, 1_024.0, 768.0);
    let rect = view.rect(view.camera_center(Vec2::new(900.0, 700.0), 1_024.0, 768.0));

    // Assert
    assert!((view.zoom() - 800.0 / 1_024.0).abs() < 1e-6);
    assert!(rect.0 >= -1e-3 && rect.2 <= 1_024.0 + 1e-3, "{rect:?}");
    assert!(rect.1 >= -1e-3 && rect.3 <= 768.0 + 1e-3, "{rect:?}");
}

#[test]
fn a_map_smaller_than_the_source_view_keeps_the_source_view() {
    // Arrange
    let requested = 0.8;

    // Act
    let view = WorldView::for_map(requested, 640.0, 480.0);

    // Assert
    assert_eq!(view.zoom(), 1.0);
}

#[test]
fn held_pointer_offset_is_clamped_to_the_plane_then_unzoomed() {
    // Arrange
    let view = view(0.8);

    // Act
    let offset =
        view.clamped_screen_offset_to_world(1.0, Vec2::new(900.0, -900.0), Vec2::new(399.0, 299.0));

    // Assert
    assert!((offset - Vec2::new(399.0 / 0.8, -300.0 / 0.8)).length() < 1e-3);
}

#[test]
fn fifty_percent_shows_four_times_the_source_area() {
    // Arrange
    let view = view(0.5);

    // Act
    let (left, top, right, bottom) = view.rect(Vec2::new(3_000.0, 2_000.0));

    // Assert
    assert_eq!((right - left, bottom - top), (1_600.0, 1_200.0));
    assert_eq!(view.world_scale(2.0), 1.0);
}

#[test]
fn sixty_percent_picks_the_world_point_under_a_corner_click() {
    // Arrange: the plane's top-left corner in a 1600x1200 window.
    let view = view(0.6);
    let camera = Vec2::new(2_000.0, 1_500.0);

    // Act
    let picked = view.screen_offset_to_world(2.0, Vec2::new(-800.0, -600.0)).unwrap();
    let unzoomed = view.plane_to_unzoomed(Vec2::ZERO);

    // Assert
    assert!((camera + picked - Vec2::new(2_000.0 - 400.0 / 0.6, 1_500.0 - 300.0 / 0.6)).length() < 1e-2);
    assert!((unzoomed - (SOURCE_HALF - SOURCE_HALF / 0.6)).length() < 1e-3);
}

#[test]
fn small_maps_still_fill_the_plane_at_fifty_and_sixty_percent() {
    for (requested, (w, h)) in [(0.5, (1_200.0, 1_800.0)), (0.6, (1_600.0, 700.0)), (0.5, (900.0, 650.0))] {
        // Arrange
        let pos = Vec2::new(w - 10.0, h - 10.0);

        // Act
        let view = WorldView::for_map(requested, w, h);
        let rect = view.rect(view.camera_center(pos, w, h));

        // Assert: zoomed in only as far as the shorter side needs.
        let fill = (800.0 / w).max(600.0 / h);
        assert!((view.zoom() - fill.max(requested)).abs() < 1e-6, "{requested} {w}x{h}: {}", view.zoom());
        assert!(rect.0 >= -1e-3 && rect.2 <= w + 1e-3, "{requested} {w}x{h}: {rect:?}");
        assert!(rect.1 >= -1e-3 && rect.3 <= h + 1e-3, "{requested} {w}x{h}: {rect:?}");
    }
}

#[test]
fn widescreen_viewport_expands_horizontally_with_strict_one_to_one_scale() {
    // Arrange: 2400x1080 (20:9 landscape phone) -> logical_scale = 1080 / 600 = 1.8.
    let (win_w, win_h) = (2_400.0, 1_080.0);
    let plane_scale = crate::game_ui::root::logical_scale(win_w, win_h);
    let plane_half = viewport_plane_half(win_w, win_h);

    // Act
    let view = WorldView::for_viewport(1.0, BIG_MAP.0, BIG_MAP.1, plane_half);
    let scale = view.world_scale(plane_scale);
    let camera = Vec2::new(3_000.0, 2_000.0);
    // An actor in the right widescreen wing (600 world px right of camera, outside 4:3's 400 px).
    let wing_actor = Vec2::new(3_600.0, 2_150.0);
    let drawn_offset = (wing_actor - camera) * scale;
    let picked = camera + view.screen_offset_to_world(plane_scale, drawn_offset).unwrap();

    // Assert: height stays 300 source px, width grows to ~666.67 source px, X and Y use one scalar.
    assert!((plane_scale - 1.8).abs() < 1e-5);
    assert!((plane_half.x - 2_400.0 * 0.5 / 1.8).abs() < 1e-3, "{plane_half}");
    assert!((plane_half.y - 300.0).abs() < 1e-3, "{plane_half}");
    assert!((scale - 1.8).abs() < 1e-5);
    assert!(picked.distance(wing_actor) < 1e-3, "{picked} != {wing_actor}");
}

#[test]
fn widescreen_camera_clamp_and_fill_zoom_keep_map_edges_inside_viewport() {
    // Arrange: 20:9 plane_half = (666.67, 300); a 1200x900 map is narrower than 2 * 666.67 = 1333.33.
    let plane_half = viewport_plane_half(2_400.0, 1_080.0);

    // Act
    let big = WorldView::for_viewport(1.0, BIG_MAP.0, BIG_MAP.1, plane_half);
    let left_edge = big.rect(big.camera_center(Vec2::new(10.0, 10.0), BIG_MAP.0, BIG_MAP.1));
    let right_edge = big.rect(big.camera_center(Vec2::new(6_390.0, 4_790.0), BIG_MAP.0, BIG_MAP.1));
    let narrow = WorldView::for_viewport(0.8, 1_200.0, 900.0, plane_half);

    // Assert: big map clamps cleanly at 0 and BIG_MAP; narrow map stays capped at 1.0 without stretching.
    assert!((left_edge.0 - 0.0).abs() < 1e-3 && (left_edge.1 - 0.0).abs() < 1e-3, "{left_edge:?}");
    assert!((right_edge.2 - BIG_MAP.0).abs() < 1e-2 && (right_edge.3 - BIG_MAP.1).abs() < 1e-3, "{right_edge:?}");
    assert_eq!(narrow.zoom(), 1.0);
}
