//! 界面缩放 for the draggable 仙侣助手 window: a drag moves the drawn window
//! 1:1 with the pointer at every step, with no jump where the window crosses
//! the plane edges or the top/bottom bar bands (design doc decision 37).
use bevy_egui::egui;

use super::{window_plane, window_rect};
use crate::screen_ui::root::SourcePlane;

/// A 1600x1200 window: letterbox scale 2.
fn plane(ui_scale: f32) -> SourcePlane {
    SourcePlane::from_viewport(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1200.0)))
        .with_ui_scale(ui_scale)
}

/// The drawn top-left corner, in base source pixels, of the window at `position`.
fn drawn(ui_scale: f32, position: [i32; 2]) -> (f32, f32) {
    let rect = window_plane(plane(ui_scale), position).to_base(window_rect(position));
    (rect.0, rect.1)
}

/// Every one-pixel drag step along `path` moves the drawn window by at most
/// one base pixel on each axis (exactly one unless the off-screen clamp holds it).
fn assert_continuous(ui_scale: f32, path: impl Iterator<Item = [i32; 2]>) {
    let path = path.collect::<Vec<_>>();
    for pair in path.windows(2) {
        let (from, to) = (drawn(ui_scale, pair[0]), drawn(ui_scale, pair[1]));
        let step = ((to.0 - from.0).abs(), (to.1 - from.1).abs());
        assert!(
            step.0 <= 1.01 && step.1 <= 1.01,
            "{}%: drag {:?} -> {:?} jumped the window {:?} -> {:?}",
            ui_scale * 100.0,
            pair[0],
            pair[1],
            from,
            to
        );
    }
}

#[test]
fn dragging_across_the_left_edge_band_never_jumps() {
    for ui_scale in [0.7, 1.0, 1.2] {
        // Arrange: from x = 40 to the plane's left edge at mid height.
        let path = (0..=40).rev().map(|x| [x, 200]);

        // Act & Assert
        assert_continuous(ui_scale, path);
    }
}

#[test]
fn dragging_across_the_right_edge_band_never_jumps() {
    for ui_scale in [0.7, 1.0, 1.2] {
        // Arrange: the 435-wide window's right edge passes 798.
        let path = (330..=365).map(|x| [x, 200]);

        // Act & Assert
        assert_continuous(ui_scale, path);
    }
}

#[test]
fn dragging_across_the_top_bar_band_never_jumps() {
    for ui_scale in [0.7, 1.0, 1.2] {
        // Arrange: the window top (position y - 18) passes 17..=20.
        let path = (25..=50).rev().map(|y| [180, y]);

        // Act & Assert
        assert_continuous(ui_scale, path);
    }
}

#[test]
fn dragging_across_the_bottom_bar_band_never_jumps() {
    for ui_scale in [0.7, 1.0, 1.2] {
        // Arrange: the 384-high window's bottom edge passes 529..=539.
        let path = (150..=185).map(|y| [180, y]);

        // Act & Assert
        assert_continuous(ui_scale, path);
    }
}

#[test]
fn a_drag_stays_one_to_one_with_the_pointer_away_from_the_clamp() {
    for ui_scale in [0.7, 1.2] {
        // Arrange: well inside the plane.
        let (start, end) = ([150, 120], [190, 150]);

        // Act
        let (from, to) = (drawn(ui_scale, start), drawn(ui_scale, end));

        // Assert: 40 / 30 base pixels of pointer motion move the window as much.
        assert!(((to.0 - from.0) - 40.0).abs() < 0.01, "{ui_scale}: {from:?} -> {to:?}");
        assert!(((to.1 - from.1) - 30.0).abs() < 0.01, "{ui_scale}: {from:?} -> {to:?}");
    }
}
