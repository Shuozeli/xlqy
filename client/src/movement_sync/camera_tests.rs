use super::camera::{source_camera_center, step_smooth_focus, step_visual_camera};
use bevy::prelude::Vec2;

#[test]
fn camera_stops_at_the_top_left_map_edge() {
    // Arrange: KmMap::MoveTo clamps the view's top-left to (0, 0).
    let player = Vec2::new(100.0, 50.0);

    // Act
    let camera = source_camera_center(player, 4_000.0, 3_000.0);

    // Assert
    assert_eq!(camera, Vec2::new(400.0, 300.0));
}

#[test]
fn camera_stops_at_the_bottom_right_map_edge() {
    // Arrange
    let player = Vec2::new(3_990.0, 2_990.0);

    // Act
    let camera = source_camera_center(player, 4_000.0, 3_000.0);

    // Assert
    assert_eq!(camera, Vec2::new(3_600.0, 2_700.0));
}

#[test]
fn camera_follows_the_player_away_from_edges() {
    // Arrange
    let player = Vec2::new(2_000.0, 1_500.0);

    // Act
    let camera = source_camera_center(player, 4_000.0, 3_000.0);

    // Assert
    assert_eq!(camera, player);
}

#[test]
fn smooth_scroll_snaps_across_large_teleports() {
    let mut focus = Vec2::new(100.0, 100.0);
    let mut speed = 2.0;

    step_smooth_focus(
        &mut focus,
        &mut speed,
        Vec2::new(900.0, 100.0),
        6.0,
        1.0,
    );

    assert_eq!(focus, Vec2::new(900.0, 100.0));
}

#[test]
fn smooth_scroll_accelerates_far_from_player_and_decelerates_near_player() {
    let mut focus = Vec2::new(100.0, 100.0);
    let mut speed = 2.0;

    // Outside 64px horizontal threshold: accelerates from 2 -> 3 and steps +3.
    step_smooth_focus(
        &mut focus,
        &mut speed,
        Vec2::new(200.0, 100.0),
        6.0,
        1.0,
    );
    assert_eq!(speed, 3.0);
    assert_eq!(focus, Vec2::new(103.0, 100.0));

    // Inside (64, 48) threshold but outside (10, 5) deadzone: decelerates to 2.
    focus = Vec2::new(170.0, 100.0);
    step_smooth_focus(
        &mut focus,
        &mut speed,
        Vec2::new(200.0, 100.0),
        6.0,
        1.0,
    );
    assert_eq!(speed, 2.0);
    assert_eq!(focus, Vec2::new(172.0, 100.0));

    // Inside (10, 5) deadzone: holds steady.
    focus = Vec2::new(195.0, 97.0);
    step_smooth_focus(
        &mut focus,
        &mut speed,
        Vec2::new(200.0, 100.0),
        6.0,
        1.0,
    );
    assert_eq!(focus, Vec2::new(195.0, 97.0));
}

#[test]
fn smooth_scroll_never_steps_past_the_hero() {
    // Arrange: full camera speed (18 px/tick), 12 px from the hero.
    let mut focus = Vec2::new(1_000.0, 500.0);
    let mut speed = 18.0;

    // Act
    step_smooth_focus(&mut focus, &mut speed, Vec2::new(1_012.0, 500.0), 9.0, 1.0);

    // Assert: the view lands on the hero instead of overshooting it.
    assert_eq!(focus, Vec2::new(1_012.0, 500.0));
}

#[test]
fn smooth_scroll_dead_zone_is_in_screen_pixels_at_fifty_percent() {
    // Arrange: 16 world px = 8 screen px at 50%, inside the 10 px dead zone.
    let mut focus = Vec2::new(1_000.0, 500.0);
    let mut speed = 2.0;

    // Act
    step_smooth_focus(&mut focus, &mut speed, Vec2::new(1_016.0, 500.0), 4.0, 0.5);

    // Assert
    assert_eq!(focus, Vec2::new(1_000.0, 500.0));
}

#[test]
fn smooth_scroll_steps_screen_pixels_at_fifty_percent() {
    // Arrange: 200 world px = 100 screen px off at 50%.
    let mut focus = Vec2::new(1_000.0, 500.0);
    let mut speed = 2.0;

    // Act: accelerates to 3 screen px = 6 world px.
    step_smooth_focus(&mut focus, &mut speed, Vec2::new(1_200.0, 500.0), 4.0, 0.5);

    // Assert
    assert_eq!(focus, Vec2::new(1_006.0, 500.0));
}

#[test]
fn smooth_scroll_snaps_when_the_hero_is_off_the_zoomed_plane() {
    // Arrange: 700 world px = 350 screen px at 50%: still on the plane.
    let mut focus = Vec2::new(1_000.0, 500.0);
    let mut speed = 2.0;

    // Act
    step_smooth_focus(&mut focus, &mut speed, Vec2::new(1_700.0, 500.0), 4.0, 0.5);

    // Assert: a smooth step, not the off-plane snap.
    assert_eq!(focus, Vec2::new(1_006.0, 500.0));
}

#[test]
fn display_position_finishes_final_arrival_tick_without_stop_snap() {
    let walker = crate::Walker {
        motion: xlqy_movement::Walker {
            moving: true,
            tick_interpolating: true,
            prev_tick_pos: Vec2::new(1_000.0, 500.0),
            pos: Vec2::new(1_008.0, 504.0),
            tick_carry: 0.02, // halfway through a 40 ms source tick
            ..Default::default()
        },
        camera: Vec2::new(1_008.0, 504.0),
        smooth_camera: Vec2::new(1_004.0, 502.0),
        smooth_camera_ready: true,
        ..Default::default()
    };

    assert_eq!(walker.display_pos(), Vec2::new(1_004.0, 502.0));
    assert_eq!(walker.display_camera(), Vec2::new(1_004.0, 502.0));

    // When `arrive()` flips `moving = false` mid-tick, `tick_interpolating`
    // stays true until the next whole tick so the hero glides cleanly into the
    // destination instead of snapping forward on arrival.
    let arriving = crate::Walker {
        motion: xlqy_movement::Walker {
            moving: false,
            ..walker.motion
        },
        ..walker
    };
    assert_eq!(arriving.display_pos(), Vec2::new(1_004.0, 502.0));

    // Once the next whole tick clears `tick_interpolating`, `display_pos()`
    // rests at the exact destination.
    let settled = crate::Walker {
        motion: xlqy_movement::Walker {
            tick_interpolating: false,
            ..arriving.motion
        },
        ..arriving
    };
    assert_eq!(settled.display_pos(), Vec2::new(1_008.0, 504.0));
}

#[test]
fn multi_tick_frame_records_only_the_last_tick_for_subtick_interpolation() {
    // Arrange: a 90 ms frame covers 2 source ticks at foot speed 4 (8 px/tick).
    let mut walker = crate::Walker::from(xlqy_movement::Walker {
        pos: Vec2::new(1_000.0, 500.0),
        prev_tick_pos: Vec2::new(1_000.0, 500.0),
        last_server: Vec2::new(1_000.0, 500.0),
        target: Some(Vec2::new(1_064.0, 500.0)),
        have_pos: true,
        ..Default::default()
    });
    let mut actions = crate::Actions::default();
    let grid = crate::MapGrid::default();

    // Act
    super::route_ticks::advance_clock(&mut walker, 0.09);
    let ticks = walker.frame_ticks;
    assert_eq!(ticks, 2);
    super::route_ticks::run(&mut walker, &mut actions, &grid, 4, ticks);

    // Assert: `pos` advanced 2 ticks (+16 px), while `prev_tick_pos` holds the
    // 1-tick predecessor (+8 px) so sub-tick interpolation never surges at 2x.
    assert_eq!(walker.pos, Vec2::new(1_016.0, 500.0));
    assert_eq!(walker.prev_tick_pos, Vec2::new(1_008.0, 500.0));
    assert_eq!(walker.pos - walker.prev_tick_pos, Vec2::new(8.0, 0.0));
    assert!(walker.tick_interpolating);
}

#[test]
fn visual_camera_eases_bounds_lag_snaps_teleports_and_settles() {
    let dt = 1.0 / 60.0;
    // Teleport across >400 screen px snaps immediately.
    let snapped = step_visual_camera(Vec2::new(100.0, 100.0), Vec2::new(1_000.0, 100.0), 0.7, dt);
    assert_eq!(snapped, Vec2::new(1_000.0, 100.0));

    // Constant-speed motion at every zoom stays strictly within the 20 px
    // screen-space lag cap and never overshoots when stopping.
    for zoom in [0.5_f32, 0.7, 1.0] {
        let mut cam = Vec2::new(1_000.0, 500.0);
        let mut target = cam;
        for _ in 0..90 {
            target.x += 500.0 * dt; // max mount speed (10)
            cam = step_visual_camera(cam, target, zoom, dt);
            let lag_screen = ((target - cam) * zoom).length();
            assert!(
                lag_screen <= 20.01,
                "visual camera lag {lag_screen} exceeded 20 px at zoom {zoom}"
            );
            assert!(cam.x <= target.x + 1e-4, "visual camera overshot target");
        }
        // Stop moving: camera eases monotonically onto target and settles.
        let mut prev_dist = (target - cam).length();
        for _ in 0..60 {
            cam = step_visual_camera(cam, target, zoom, dt);
            let dist = (target - cam).length();
            assert!(dist <= prev_dist + 1e-4, "camera oscillated while settling");
            prev_dist = dist;
        }
        assert_eq!(cam, target);
    }
}

#[test]
fn visual_camera_damps_start_stop_and_staircase_velocity_jumps() {
    let dt = 1.0 / 60.0;
    let zoom = 0.7;
    let mut cam = Vec2::new(1_000.0, 500.0);
    let mut target = cam;
    let mut prev_vel = Vec2::ZERO;
    let mut max_vel_jump = 0.0_f32;
    let mut max_offset = 0.0_f32;

    // 2 seconds of alternating E / SE staircase motion at foot speed (200 px/s X, 100 px/s Y)
    for frame in 0..120 {
        let phase = (frame / 19) % 2;
        target.x += 200.0 * dt;
        if phase == 1 {
            target.y += 100.0 * dt;
        }
        let next = step_visual_camera(cam, target, zoom, dt);
        let vel = (next - cam) / dt * zoom;
        if frame > 0 {
            max_vel_jump = max_vel_jump.max((vel - prev_vel).length());
        }
        max_offset = max_offset.max(((target - next) * zoom).length());
        prev_vel = vel;
        cam = next;
    }

    // Rigid 1:1 lock has a 140 px/s instant start jump and 70 px/s staircase
    // Y-velocity snaps; exponential damping keeps peak velocity jump well under 50 px/s.
    assert!(
        max_vel_jump < 50.0,
        "expected damped velocity jump < 50 px/s, got {max_vel_jump}"
    );
    assert!(
        max_offset <= 20.01,
        "expected hero offset <= 20 screen px, got {max_offset}"
    );
}
