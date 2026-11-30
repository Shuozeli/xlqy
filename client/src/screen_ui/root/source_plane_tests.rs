//! 界面缩放 placement maths (design doc decision 37): anchored HUD parts,
//! docked and centred windows, the off-screen clamp and pointer mapping.
use bevy_egui::egui;

use super::*;

/// A 1600x1200 window: letterbox scale 2, origin at the top-left corner.
fn plane(ui_scale: f32) -> SourcePlane {
    SourcePlane::from_viewport(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1200.0)))
        .with_ui_scale(ui_scale)
}

/// `local` placed by `placed`, in base source coordinates (2 screen px each).
fn base_rect(placed: SourcePlane, local: SourceRect) -> SourceRect {
    placed.to_base(local)
}

fn close(a: SourceRect, b: SourceRect) -> bool {
    [(a.0, b.0), (a.1, b.1), (a.2, b.2), (a.3, b.3)].iter().all(|(x, y)| (x - y).abs() < 0.01)
}

#[test]
fn at_one_hundred_percent_every_placement_is_the_source_plane() {
    // Arrange
    let source = plane(1.0);

    // Act
    let placements = [
        source.place_top_bar(),
        source.place_bottom_bar(),
        source.place_top_left(),
        source.place_top_right(),
        source.place_chat_log(),
        source.place_window((490.0, 18.0, 309.0, 408.0)),
        source.place_window((150.0, 56.0, 500.0, 412.0)),
        source.place_at((700.0, 500.0, 200.0, 200.0)),
    ];

    // Assert: nothing moves for a player who never picks a step.
    for placed in placements {
        assert!(placed.is_base(), "{placed:?}");
        assert_eq!(placed.placement(), None);
    }
}

#[test]
fn bottom_bar_at_seventy_percent_stays_on_the_bottom_edge_centred() {
    // Arrange
    let source = plane(0.7);

    // Act
    let bar = base_rect(source.place_bottom_bar(), (0.0, BOTTOM_BAR_TOP, 800.0, 65.0));

    // Assert
    assert!(close(bar, (120.0, 554.5, 560.0, 45.5)), "{bar:?}");
}

#[test]
fn top_bar_at_seventy_percent_stays_on_the_top_edge_centred() {
    // Arrange
    let source = plane(0.7);

    // Act
    let bar = base_rect(source.place_top_bar(), (0.0, 0.0, 800.0, TOP_BAR_HEIGHT));

    // Assert
    assert!(close(bar, (120.0, 0.0, 560.0, 12.6)), "{bar:?}");
}

#[test]
fn full_width_bars_keep_the_source_size_above_one_hundred_percent() {
    // Arrange
    let source = plane(1.2);

    // Act
    let top = base_rect(source.place_top_bar(), (0.0, 0.0, 800.0, TOP_BAR_HEIGHT));
    let bottom = base_rect(source.place_bottom_bar(), (0.0, BOTTOM_BAR_TOP, 800.0, 65.0));

    // Assert: 960 px would leave the plane, so the bars cannot grow.
    assert!(close(top, (0.0, 0.0, 800.0, 18.0)), "{top:?}");
    assert!(close(bottom, (0.0, 535.0, 800.0, 65.0)), "{bottom:?}");
}

#[test]
fn minimap_corner_stays_in_the_top_right_under_the_bar() {
    // Arrange: the 150x120 small minimap at its source spot.
    let minimap = (650.0, 17.0, 150.0, 120.0);

    // Act
    let small = base_rect(plane(0.7).place_top_right(), minimap);
    let large = base_rect(plane(1.2).place_top_right(), minimap);

    // Assert: the right edge and the bar edge are kept at 70% and 120%.
    assert!(close(small, (695.0, 11.9, 105.0, 84.0)), "{small:?}");
    assert!(close(large, (620.0, 16.8, 180.0, 144.0)), "{large:?}");
}

#[test]
fn status_effects_stay_in_the_top_left_under_the_bar() {
    // Arrange: the first 30x30 effect icon.
    let icon = (10.0, 20.0, 30.0, 30.0);

    // Act
    let small = base_rect(plane(0.7).place_top_left(), icon);
    let large = base_rect(plane(1.2).place_top_left(), icon);

    // Assert
    assert!(close(small, (7.0, 14.0, 21.0, 21.0)), "{small:?}");
    assert!(close(large, (12.0, 20.4, 36.0, 36.0)), "{large:?}");
}

#[test]
fn chat_log_stands_on_the_bottom_panel_at_the_left_edge() {
    // Arrange: the source chat log box.
    let log = (0.0, 390.0, 568.0, 145.0);

    // Act
    let small = base_rect(plane(0.7).place_chat_log(), log);
    let large = base_rect(plane(1.2).place_chat_log(), log);

    // Assert: its bottom meets the scaled panel top (554.5 / 535).
    assert!(close(small, (0.0, 453.0, 397.6, 101.5)), "{small:?}");
    assert!((small.1 + small.3 - 554.5).abs() < 0.01);
    assert!(close(large, (0.0, 361.0, 681.6, 174.0)), "{large:?}");
    assert!((large.1 + large.3 - 535.0).abs() < 0.01);
}

#[test]
fn docked_windows_keep_their_edge_under_the_top_bar() {
    // Arrange: 背包 docks right, 人物 docks left, both under the bar.
    let inventory = (490.0, 18.0, 309.0, 408.0);
    let character = (0.0, 18.0, 320.0, 400.0);

    // Act
    let inventory_70 = base_rect(plane(0.7).place_window(inventory), inventory);
    let character_120 = base_rect(plane(1.2).place_window(character), character);

    // Assert
    assert!(close(inventory_70, (583.0, 12.6, 216.3, 285.6)), "{inventory_70:?}");
    assert!(close(character_120, (0.0, 18.0, 384.0, 480.0)), "{character_120:?}");
}

#[test]
fn centred_windows_stay_centred_at_seventy_and_one_hundred_twenty_percent() {
    // Arrange: 系统设置 and 宝石镶嵌 sit around the plane centre.
    let system = (150.0, 56.0, 500.0, 412.0);
    let inlay = (130.0, 40.0, 540.0, 456.0);

    // Act
    let system_70 = base_rect(plane(0.7).place_window(system), system);
    let inlay_120 = base_rect(plane(1.2).place_window(inlay), inlay);

    // Assert: same centre, scaled size.
    let centre = |r: SourceRect| (r.0 + r.2 * 0.5, r.1 + r.3 * 0.5);
    assert!(close(system_70, (225.0, 117.8, 350.0, 288.4)), "{system_70:?}");
    assert!((centre(system_70).0 - centre(system).0).abs() < 0.01);
    assert!((centre(system_70).1 - centre(system).1).abs() < 0.01);
    assert!(close(inlay_120, (76.0, 0.0, 648.0, 547.2)), "{inlay_120:?}");
    assert!((centre(inlay_120).0 - centre(inlay).0).abs() < 0.01);
}

#[test]
fn one_hundred_twenty_percent_never_pushes_a_window_off_the_plane() {
    // Arrange: off-centre 活动中心, edge 留言 tip and a full-height window.
    let windows = [
        (16.0, 52.0, 548.0, 434.0),
        (504.0, 463.0, 296.0, 76.0),
        (690.0, 190.0, 110.0, 320.0),
        (240.0, 180.0, 317.0, 157.0),
        (0.0, 0.0, 800.0, 600.0),
    ];

    for window in windows {
        // Act
        let placed = base_rect(plane(1.2).place_window(window), window);

        // Assert
        assert!(
            placed.0 >= -0.01 && placed.1 >= -0.01 && placed.0 + placed.2 <= 800.01 && placed.1 + placed.3 <= 600.01,
            "{window:?} -> {placed:?}"
        );
    }
}

#[test]
fn a_window_larger_than_the_plane_shrinks_to_fit_instead_of_overflowing() {
    // Arrange
    let full = (0.0, 0.0, 800.0, 600.0);

    // Act
    let placed = base_rect(plane(1.2).place_window(full), full);

    // Assert
    assert!(close(placed, full), "{placed:?}");
}

#[test]
fn full_plane_sheets_keep_covering_the_plane_at_seventy_percent() {
    // Arrange: the help pages and the world map are 800x600.
    let full = (0.0, 0.0, 800.0, 600.0);

    // Act
    let placed = plane(0.7).place_window(full);

    // Assert
    assert!(placed.is_base(), "{placed:?}");
}

#[test]
fn a_menu_opened_at_a_point_keeps_that_point_and_stays_inside() {
    // Arrange: a 40x60 player menu at (300, 200) and one at the right edge.
    let open = (300.0, 200.0, 40.0, 60.0);
    let edge = (780.0, 560.0, 40.0, 60.0);

    // Act
    let at_point = base_rect(plane(1.2).place_at(open), open);
    let at_edge = base_rect(plane(1.2).place_at(edge), edge);

    // Assert
    assert!(close(at_point, (300.0, 200.0, 48.0, 72.0)), "{at_point:?}");
    assert!(at_edge.0 + at_edge.2 <= 800.01 && at_edge.1 + at_edge.3 <= 600.01, "{at_edge:?}");
}

#[test]
fn pointer_mapping_inverts_the_placement_at_seventy_and_one_hundred_twenty_percent() {
    for ui_scale in [0.7, 0.8, 1.2] {
        // Arrange: a quick-bar slot drawn on the placed bottom bar.
        let placed = plane(ui_scale).place_bottom_bar();
        let slot = placed.rect(2.0, BOTTOM_BAR_TOP + 3.0, 37.0, 37.0);

        // Act: the pointer at the drawn slot's centre.
        let local = placed.source_point(slot.center());

        // Assert: it hits the source slot, whatever the scale.
        assert!((local.0 - 20.5).abs() < 0.01 && (local.1 - 556.5).abs() < 0.01, "{ui_scale}: {local:?}");
        assert!(placed.base().rect.contains(slot.center()));
    }
}

#[test]
fn placement_reports_the_factor_and_offset_the_trace_needs() {
    // Arrange
    let placed = plane(0.8).place_top_right();

    // Act
    let (factor, (dx, dy)) = placed.placement().expect("placed");
    let minimap = placed.to_base((650.0, 17.0, 150.0, 120.0));

    // Assert: base = local * factor + offset.
    assert!((factor - 0.8).abs() < 1e-6);
    assert!((minimap.0 - (650.0 * factor + dx)).abs() < 0.01);
    assert!((minimap.1 - (17.0 * factor + dy)).abs() < 0.01);
}

#[test]
fn the_base_plane_is_recovered_from_any_placement() {
    // Arrange
    let source = plane(0.7);

    // Act
    let base = source.place_window((150.0, 56.0, 500.0, 412.0)).base();

    // Assert
    assert!(base.is_base());
    assert_eq!(base.ui_scale(), 0.7);
    assert_eq!(base.rect(0.0, 0.0, 800.0, 600.0), base.rect);
}
