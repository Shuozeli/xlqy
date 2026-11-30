use super::click_marker::*;
use bevy::prelude::Vec2;

#[test]
fn a_new_marker_plays_nine_frames_of_eighty_milliseconds_once() {
    // Arrange
    let mut marker = ClickMarker::default();
    marker.spawn(Vec2::new(1_056.0, 1_008.0), 1_000);

    // Act
    let frames = [1_000, 1_079, 1_080, 1_400, 1_719, 1_720]
        .map(|now| marker.frames(now).first().map(|(_, frame)| *frame));

    // Assert
    assert_eq!(frames, [Some(0), Some(0), Some(1), Some(5), Some(8), None]);
}

#[test]
fn the_marker_stays_pinned_at_the_snapped_click_point() {
    // Arrange
    let mut marker = ClickMarker::default();
    let point = Vec2::new(1_056.0, 1_008.0);
    marker.spawn(point, 0);

    // Act
    let shown = marker.frames(400);

    // Assert
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].0.point, point);
}

#[test]
fn every_new_click_spawns_its_own_marker_while_older_ones_finish() {
    // Arrange
    let mut marker = ClickMarker::default();
    marker.spawn(Vec2::new(32.0, 16.0), 0);
    marker.spawn(Vec2::new(96.0, 48.0), 500);

    // Act
    let shown = marker.frames(600);

    // Assert
    assert_eq!(
        shown
            .iter()
            .map(|(instance, frame)| (instance.point, *frame))
            .collect::<Vec<_>>(),
        vec![(Vec2::new(32.0, 16.0), 7), (Vec2::new(96.0, 48.0), 1)]
    );
}

#[test]
fn retire_removes_markers_after_their_last_frame() {
    // Arrange
    let mut marker = ClickMarker::default();
    marker.spawn(Vec2::new(32.0, 16.0), 0);
    marker.spawn(Vec2::new(96.0, 48.0), 500);

    // Act
    marker.retire(720);

    // Assert
    assert_eq!(marker.frames(720).len(), 1);
    assert!(!marker.is_empty());
}

#[test]
fn rapid_clicks_keep_only_the_newest_markers() {
    // Arrange
    let mut marker = ClickMarker::default();

    // Act
    for index in 0..20 {
        marker.spawn(Vec2::new(index as f32, 0.0), index);
    }

    // Assert
    let shown = marker.frames(20);
    assert_eq!(shown.len(), 8);
    assert_eq!(shown[0].0.point.x, 12.0);
}

#[test]
fn the_image_centre_is_the_anchor_point() {
    // Arrange: source centre (149, 178) on a 300x300 canvas.
    let expected = Vec2::new(149.0 / 300.0 - 0.5, 0.5 - 178.0 / 300.0);

    // Act
    let anchor = anchor();

    // Assert
    assert_eq!(anchor.0, expected);
}

#[test]
fn constants_match_the_packaged_marker_declaration() {
    // Arrange: the offline declaration is a build input; read it only here.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let source = std::fs::read(root.join("ui/click-marker/manifest.json")).unwrap();
    let manifest: serde_json::Value = serde_json::from_slice(&source).unwrap();

    // Act
    let declared = &manifest["markers"][0];

    // Assert
    assert_eq!(manifest["schema_version"], 1);
    assert_eq!(declared["id"], "ground-click");
    assert_eq!(declared["width"].as_f64(), Some(f64::from(WIDTH)));
    assert_eq!(declared["height"].as_f64(), Some(f64::from(HEIGHT)));
    assert_eq!(declared["center_x"].as_f64(), Some(f64::from(CENTER_X)));
    assert_eq!(declared["center_y"].as_f64(), Some(f64::from(CENTER_Y)));
    assert_eq!(declared["frame_ms"].as_u64(), Some(FRAME_MS));
    let frames = declared["frames"].as_array().unwrap();
    assert_eq!(frames.len() as u64, FRAME_COUNT);
    for (index, frame) in frames.iter().enumerate() {
        let path = frame_path(index as u64);
        assert_eq!(
            frame["file"].as_str(),
            path.rsplit('/').next(),
            "frame {index}"
        );
        assert!(root.join(path.trim_start_matches("assets/")).is_file());
    }
}

#[test]
fn locked_target_ring_tracks_live_ground_position_and_hides_when_dead() {
    let mut world = crate::ui::WorldSnapshot::default();
    world.entities.push(crate::ui::Entity {
        id: "entity/player/jumper".into(),
        kind: "player".into(),
        state: 6,
        ..Default::default()
    });
    world.entities.push(crate::ui::Entity {
        id: "entity/enemy/dead".into(),
        kind: "enemy".into(),
        state: 8,
        ..Default::default()
    });
    let positions = [
        xlqy_core::RemoteMotionPoint { x: 250.0, y: 36.0 },
        xlqy_core::RemoteMotionPoint { x: 400.0, y: 300.0 },
    ];
    let lifts = [64, 0];

    assert_eq!(
        locked_target_ground_position(&world, &positions, &lifts, Some("entity/player/jumper")),
        Some(Vec2::new(250.0, 100.0))
    );
    assert_eq!(
        locked_target_ground_position(&world, &positions, &lifts, Some("entity/enemy/dead")),
        None
    );
    assert_eq!(
        locked_target_ground_position(&world, &positions, &lifts, Some("entity/missing")),
        None
    );
}
