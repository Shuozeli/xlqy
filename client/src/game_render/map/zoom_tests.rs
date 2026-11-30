use bevy::prelude::Vec2;

use super::*;

#[test]
fn zoomed_view_draws_the_wider_neighbourhood() {
    // Arrange: an object 700 px right of the camera (past 400 + 192, within 571 + 192).
    let camera = Vec2::new(2_000.0, 2_000.0);
    let zoomed = WorldView::for_map(0.7, 8_000.0, 8_000.0);

    // Act
    let source = intersects_view(2_700.0, 1_990.0, 2_710.0, 2_010.0, view_rect(camera, WorldView::default()));
    let wide = intersects_view(2_700.0, 1_990.0, 2_710.0, 2_010.0, view_rect(camera, zoomed));
    let (c0, c1, _, _) = fallback_grid_range(camera, zoomed);

    // Assert
    assert!(!source && wide);
    assert!(c0 as f32 * LOADING_GRID_CELL <= 2_000.0 - 400.0 / 0.7);
    assert!(c1 as f32 * LOADING_GRID_CELL >= 2_000.0 + 400.0 / 0.7);
}

#[test]
fn fifty_percent_view_draws_and_grids_the_whole_wide_neighbourhood() {
    // Arrange: an object 950 px right of the camera (past 800, within 800 + 192).
    let camera = Vec2::new(4_000.0, 3_000.0);
    let widest = WorldView::for_map(0.5, 8_000.0, 8_000.0);

    // Act
    let seventy = intersects_view(4_950.0, 2_990.0, 4_960.0, 3_010.0, view_rect(camera, WorldView::for_map(0.7, 8_000.0, 8_000.0)));
    let fifty = intersects_view(4_950.0, 2_990.0, 4_960.0, 3_010.0, view_rect(camera, widest));
    let (c0, c1, r0, r1) = fallback_grid_range(camera, widest);

    // Assert
    assert!(!seventy && fifty);
    assert!(c0 as f32 * LOADING_GRID_CELL <= 4_000.0 - 800.0);
    assert!(c1 as f32 * LOADING_GRID_CELL >= 4_000.0 + 800.0);
    assert!(r0 as f32 * LOADING_GRID_CELL <= 3_000.0 - 600.0);
    assert!(r1 as f32 * LOADING_GRID_CELL >= 3_000.0 + 600.0);
}
