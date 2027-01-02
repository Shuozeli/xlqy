use super::*;

#[test]
fn source_plane_is_uniform_and_centered() {
    let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(1280.0, 800.0),
    ));
    assert!((plane.scale - 4.0 / 3.0).abs() < 0.0001);
    assert!((plane.origin.x - 106.666_66).abs() < 0.001);
    assert_eq!(plane.origin.y, 0.0);
    let panel = plane.rect(150.0, 50.0, 480.0, 376.0);
    assert!((panel.min.x - 306.666_66).abs() < 0.001);
    assert!((panel.max.y - 568.0).abs() < 0.001);
}

#[test]
fn empty_screen_frame_does_not_claim_the_world_viewport() {
    let capture = ScreenInputCapture::default();
    assert!(!capture.pointer);
    assert!(!capture.wheel);
    assert!(capture.pointer_rects.is_empty());
}

#[test]
fn pregame_capture_discards_per_frame_interaction_rectangles() {
    // Arrange
    let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(800.0, 600.0),
    ));
    let mut interactions = vec![plane.rect, plane.rect(10.0, 20.0, 30.0, 40.0)];

    // Act
    let capture = pregame_capture(plane, true, &mut interactions);

    // Assert
    assert!(interactions.is_empty());
    assert!(capture.pointer);
    assert!(capture.keyboard);
    assert_eq!(capture.pointer_rects, vec![plane.rect]);
}

#[test]
fn every_window_has_a_unique_egui_area_layer() {
    let layers = crate::ui::WindowId::ALL.map(window_layer_id);
    for (index, layer) in layers.iter().enumerate() {
        assert!(layers[..index].iter().all(|prior| prior != layer));
        assert_eq!(layer.order, egui::Order::Foreground);
    }
}

#[test]
fn pregame_images_are_released_once_when_entering_the_game() {
    // Arrange
    let mut runtime = ScreenUiRuntime::default();
    assert!(!runtime.entered_game_after_pregame(false));
    assert!(!runtime.entered_game_after_pregame(false));

    // Act
    let first_game_frame = runtime.entered_game_after_pregame(true);
    let next_game_frame = runtime.entered_game_after_pregame(true);

    // Assert
    assert!(first_game_frame);
    assert!(!next_game_frame);
    assert!(!runtime.entered_game_after_pregame(true));
}

#[test]
fn same_map_teleport_recenters_a_panned_minimap_only_on_placement() {
    let mut runtime = ScreenUiRuntime::default();
    let mut model = crate::ui::UiModel::default();
    runtime.follow_placement(7, &mut model);
    model.minimap_pan = Some((80, 60));
    runtime.follow_placement(7, &mut model);
    assert_eq!(model.minimap_pan, Some((80, 60)));

    runtime.follow_placement(8, &mut model);
    assert_eq!(model.minimap_pan, None);
}
