//! Source `KmMap::MoveTo` and `KmGame::MoveMap` (`GameMain.cpp:186-246`)
//! camera follow.
//!
//! Design decision 39 (2026-11-26, owner: 「人物一直居中」): the view rides
//! with the hero. Every pixel the hero walks, runs, jumps or is carried by a
//! server Plan in a frame moves the view focus by the same amount in that same
//! frame, so walking never opens a gap between the hero and the view centre
//! at any 画面缩放 step. The source `MoveMap` smooth scroll only absorbs
//! displacements that are not walking (a rejected-step correction, a Plan
//! start, a short teleport), and it runs on the source-plane (screen) scale:
//! its dead zone, thresholds, speeds and snap distance are source pixels, so
//! the catch-up looks the same at 100% and at 50%.

use bevy::prelude::*;

use super::{MapGrid, Walker};

/// Exponential smoothing time constant (seconds) for the 60/120 Hz visual
/// camera when `SmoothScroll` is enabled. A 65 ms (~2.45 Hz) first-order
/// low-pass filter eases starts/stops cleanly with zero overshoot and cuts
/// high-frequency A* staircase direction changes while keeping the hero
/// close to screen centre.
const SMOOTH_CAMERA_TAU: f32 = 0.065;
/// Maximum screen-space lag (source-plane pixels) between the visual camera
/// and its target while tracking fast mounts, well within the 24 px centred
/// budget at every zoom level.
const MAX_SMOOTH_LAG_SCREEN: f32 = 20.0;
/// Cap display delta used for camera damping so tab-resume frames cannot
/// produce a sudden overshoot or stale freeze.
const MAX_SMOOTH_DT: f32 = 0.1;
/// Sub-pixel settle threshold (world pixels) below which the smooth camera
/// locks onto its stationary target.
const SMOOTH_SETTLE_EPSILON: f32 = 0.02;

/// Source `KmMap::MoveTo` at 100%: the view's top-left follows the player but
/// stays within `[0, map - 800x600]` (clamped to 0 when the map is smaller).
#[cfg(test)]
pub(crate) fn source_camera_center(pos: Vec2, world_w: f32, world_h: f32) -> Vec2 {
    super::WorldView::default().camera_center(pos, world_w, world_h)
}

/// One 40 ms tick of `KmGame::MoveMap` (`GameMain.cpp:186-220`) on the
/// source plane at `zoom` (screen pixels = world pixels * zoom): snaps when
/// the hero is off the 800x600 plane (`|dx| > 400 || |dy| > 300`),
/// accelerates up to `2 * actor_speed` outside `(64, 48)`, decelerates down
/// to `2` inside, and steps with a `(10, 5)` dead zone and half vertical
/// speed. A step never carries the view past the hero.
pub(crate) fn step_smooth_focus(
    focus: &mut Vec2,
    speed: &mut f32,
    target: Vec2,
    actor_speed: f32,
    zoom: f32,
) {
    let zoom = zoom.max(f32::EPSILON);
    let dx = (focus.x - target.x) * zoom;
    let dy = (focus.y - target.y) * zoom;
    if dx.abs() > 400.0 || dy.abs() > 300.0 {
        *focus = target;
        return;
    }
    let max_speed = (actor_speed.max(4.0) * 2.0).max(2.0);
    if dx.abs() > 64.0 || dy.abs() > 48.0 {
        *speed = (*speed + 1.0).min(max_speed);
    } else {
        *speed = (*speed - 1.0).max(2.0);
    }
    let horizontal = if dx.abs() > 10.0 { *speed } else { 0.0 };
    let half = (*speed * 0.5).floor().max(1.0);
    let vertical = if dy.abs() > 5.0 { half } else { 0.0 };
    focus.x -= dx.signum() * horizontal.min(dx.abs()) / zoom;
    focus.y -= dy.signum() * vertical.min(dy.abs()) / zoom;
}

/// Advance the 60/120 Hz visual camera toward `target` using frame-rate-
/// independent exponential smoothing (`SMOOTH_CAMERA_TAU`), bounded by
/// `MAX_SMOOTH_LAG_SCREEN` source pixels and snapping across teleports
/// outside the 800x600 source half-plane (`400x300`).
pub(crate) fn step_visual_camera(current: Vec2, target: Vec2, zoom: f32, dt: f32) -> Vec2 {
    let zoom = zoom.max(f32::EPSILON);
    let delta_screen = (target - current) * zoom;
    if delta_screen.x.abs() > 400.0 || delta_screen.y.abs() > 300.0 {
        return target;
    }
    if dt <= 0.0 {
        return current;
    }
    let alpha = 1.0 - (-dt.min(MAX_SMOOTH_DT) / SMOOTH_CAMERA_TAU).exp();
    let mut next = current.lerp(target, alpha);
    let lag_screen = (target - next) * zoom;
    let lag_len = lag_screen.length();
    if lag_len > MAX_SMOOTH_LAG_SCREEN {
        let keep = MAX_SMOOTH_LAG_SCREEN / lag_len;
        next = target - (lag_screen * keep) / zoom;
    }
    if (target - next).length_squared() <= SMOOTH_SETTLE_EPSILON * SMOOTH_SETTLE_EPSILON {
        return target;
    }
    next
}

pub(crate) fn camera_system(
    timeline: Res<crate::clock::RenderTimeline>,
    mut walker: ResMut<Walker>,
    grid: Res<MapGrid>,
    ui_model: Res<crate::ui::UiRes>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
) {
    let smooth = ui_model.0.system_options[crate::ui::SystemOption::SmoothScroll.index()];
    let zoom = ui_model.0.settings.world_zoom.factor();
    let plane_half = if crate::runtime_config::page_flags::is_mobile_hud() {
        windows
            .single()
            .ok()
            .map_or(super::world_view::SOURCE_HALF, |window| {
                super::world_view::viewport_plane_half(window.width(), window.height())
            })
    } else {
        super::world_view::SOURCE_HALF
    };
    let view = super::WorldView::for_viewport(zoom, grid.world_w, grid.world_h, plane_half);
    walker.view = view;
    if !walker.have_pos {
        walker.camera_focus = walker.pos;
        walker.camera = view.camera_center(walker.pos, grid.world_w, grid.world_h);
        walker.smooth_camera = walker.camera;
        walker.smooth_camera_ready = false;
        return;
    }
    if !smooth {
        walker.camera_focus = walker.pos;
        walker.camera = view.camera_center(walker.pos, grid.world_w, grid.world_h);
        walker.smooth_camera =
            view.camera_center(walker.display_pos(), grid.world_w, grid.world_h);
        walker.smooth_camera_ready = true;
        return;
    }
    // The hero's own motion this frame (walk_system starts each frame at
    // `tick_origin`: local Run ticks, a jump, or a sampled server Plan). The
    // authoritative view moves with it in the same frame so hero and camera
    // never drift apart, while MoveMap absorbs non-walking displacements.
    let walked = walker.pos - walker.tick_origin;
    let mut focus = walker.camera_focus + walked;
    let mut speed = walker.camera_speed;
    let actor_speed = f32::from(super::current_run_speed());
    for _ in 0..walker.frame_ticks {
        step_smooth_focus(&mut focus, &mut speed, walker.pos, actor_speed, view.zoom());
    }
    walker.camera_focus = focus;
    walker.camera_speed = speed;
    walker.camera = view.camera_center(walker.camera_focus, grid.world_w, grid.world_h);

    let correction_offset = walker.camera_focus - walker.pos;
    let target_camera = view.camera_center(
        walker.display_pos() + correction_offset,
        grid.world_w,
        grid.world_h,
    );
    walker.smooth_camera = if walker.smooth_camera_ready {
        let next = step_visual_camera(
            walker.smooth_camera,
            target_camera,
            view.zoom(),
            timeline.delta_seconds(),
        );
        view.camera_center(next, grid.world_w, grid.world_h)
    } else {
        walker.smooth_camera_ready = true;
        target_camera
    };
}
