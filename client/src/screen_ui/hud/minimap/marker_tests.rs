use super::super::location::MinimapProjection;
use super::marker::*;

const SMALL: (f32, f32) = (160.0, 120.0);

fn projection(origin: (f32, f32)) -> MinimapProjection {
    // One world pixel per image pixel keeps the expected points readable.
    MinimapProjection {
        size: SMALL,
        source_origin: origin,
        source_size: SMALL,
        image_size: (640.0, 480.0),
        world_size: (640.0, 480.0),
    }
}

#[test]
fn target_ring_animates_one_frame_per_three_source_ticks_and_wraps_after_sixteen() {
    // Arrange
    let times = [0, 119, 120, 1_919, 1_920, 2_040];

    // Act
    let frames = times.map(target_frame);

    // Assert
    assert_eq!(frames, [0, 0, 1, 15, 16, 0]);
}

#[test]
fn target_ring_frames_match_the_exported_original_image() {
    // Arrange
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let source = std::fs::read(root.join("ui/minimap-search/manifest.json")).unwrap();
    let manifest: serde_json::Value = serde_json::from_slice(&source).unwrap();

    // Act
    let target = &manifest["markers"][0];
    let direction = &manifest["markers"][1];

    // Assert
    assert_eq!(target["id"], "search-target");
    assert_eq!(target["width"].as_f64(), Some(f64::from(TARGET_SIZE)));
    assert_eq!(
        target["center_x"].as_f64(),
        Some(f64::from(TARGET_CENTER.0))
    );
    assert_eq!(
        target["center_y"].as_f64(),
        Some(f64::from(TARGET_CENTER.1))
    );
    assert_eq!(target["frame_ticks"].as_u64(), Some(TARGET_FRAME_TICKS));
    let frames = target["frames"].as_array().unwrap();
    assert_eq!(frames.len() as u64, TARGET_FRAME_COUNT);
    for (index, frame) in frames.iter().enumerate() {
        let path = target_frame_path(index as u64);
        assert_eq!(frame["file"].as_str(), path.rsplit('/').next());
        assert!(root.join(path.trim_start_matches("assets/")).is_file());
    }
    assert_eq!(direction["id"], "search-direction");
    assert_eq!(direction["width"].as_f64(), Some(f64::from(DIRECTION_SIZE)));
    assert_eq!(
        direction["center_x"].as_f64(),
        Some(f64::from(DIRECTION_CENTER.0))
    );
    assert_eq!(
        direction["center_y"].as_f64(),
        Some(f64::from(DIRECTION_CENTER.1))
    );
    assert!(root
        .join(DIRECTION_PATH.trim_start_matches("assets/"))
        .is_file());
}

#[test]
fn target_ring_sits_two_pixels_above_an_inside_point() {
    // Arrange
    let point = (80.7, 60.2);

    // Act
    let anchor = target_anchor(point, SMALL);

    // Assert
    assert_eq!(anchor, Some((80.0, 58.0)));
}

#[test]
fn target_ring_is_hidden_on_or_beyond_the_minimap_border() {
    // Arrange
    let points = [(0.5, 10.0), (160.0, 10.0), (10.0, 0.0), (10.0, 120.0)];

    // Act
    let anchors = points.map(|point| target_anchor(point, SMALL));

    // Assert
    assert_eq!(anchors, [None; 4]);
}

#[test]
fn direction_ring_is_not_drawn_for_a_target_inside_the_minimap() {
    // Arrange
    let point = (80.0, 60.0);

    // Act
    let anchor = direction_anchor(point, SMALL);

    // Assert
    assert_eq!(anchor, None);
}

#[test]
fn direction_ring_sits_on_the_right_border_for_a_target_to_the_east() {
    // Arrange
    let point = (400.0, 60.0);

    // Act
    let anchor = direction_anchor(point, SMALL);

    // Assert
    assert_eq!(anchor, Some((158.0, 58.0)));
}

#[test]
fn direction_ring_sits_on_the_left_border_for_a_target_to_the_west() {
    // Arrange
    let point = (-100.0, 60.0);

    // Act
    let anchor = direction_anchor(point, SMALL);

    // Assert
    assert_eq!(anchor, Some((-2.0, 58.0)));
}

#[test]
fn direction_ring_follows_the_centre_line_to_the_bottom_border() {
    // Arrange: b = (180, 498), slope 440 / 100 from a = (80, 58).
    let point = (182.0, 500.0);

    // Act
    let anchor = direction_anchor(point, SMALL);

    // Assert: x = (118 - 498) / 4.4 + 180 = 93.6, truncated.
    assert_eq!(anchor, Some((93.0, 118.0)));
}

#[test]
fn direction_ring_follows_the_centre_line_to_the_top_border() {
    // Arrange: b = (98, -502), slope -560 / 18.
    let point = (100.0, -500.0);

    // Act
    let anchor = direction_anchor(point, SMALL);

    // Assert
    assert_eq!(anchor, Some((81.0, -2.0)));
}

#[test]
fn direction_ring_near_the_top_right_corner_clamps_to_the_right_inset() {
    // Arrange: slope -0.75 is steeper than the bottom-left corner slope
    // (-60 / 82), so the source classifies it as the top edge; the crossing
    // at x = 160 is clamped to the right border line.
    let point = (482.0, -240.0);

    // Act
    let anchor = direction_anchor(point, SMALL);

    // Assert
    assert_eq!(anchor, Some((158.0, -2.0)));
}

#[test]
fn search_marks_project_the_world_target_through_the_panned_window() {
    // Arrange
    let projection = projection((100.0, 100.0));

    // Act
    let inside = search_marks(&projection, 0, (150.0, 150.0));
    let east = search_marks(&projection, 0, (1_000.0, 160.0));

    // Assert
    assert_eq!(inside.target, Some((50.0, 48.0)));
    assert_eq!(inside.direction, None);
    assert_eq!(east.target, None);
    assert_eq!(east.direction, Some((158.0, 58.0)));
}

#[test]
fn whole_map_state_never_draws_the_direction_ring() {
    // Arrange
    let projection = projection((0.0, 0.0));

    // Act
    let marks = search_marks(&projection, 2, (1_000.0, 60.0));

    // Assert
    assert_eq!(marks.direction, None);
}

#[test]
fn a_small_image_map_stays_in_the_windowed_state_even_when_state_two_is_selected() {
    // Arrange
    let mut projection = projection((0.0, 0.0));
    projection.image_size = (160.0, 120.0);

    // Act
    let whole = is_whole_map(&projection, 2);

    // Assert
    assert!(!whole);
}
