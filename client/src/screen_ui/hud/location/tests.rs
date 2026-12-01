use super::*;
use crate::{ui::WorldSnapshot, Walker};
use bevy::prelude::Vec2;

fn scene() -> (WorldSnapshot, Walker) {
    let mut world = WorldSnapshot::default();
    world.char.map = "试炼幻境".into();
    world.char.x = 6090;
    world.char.y = 7145;
    let walker = Walker::from(xlqy_movement::Walker {
        have_pos: true,
        last_map: world.char.map.clone(),
        applied_placement_revision: 2,
        pos: Vec2::new(2272.0, 4528.0),
        ..Default::default()
    });
    (world, walker)
}

#[test]
fn ordinary_snapshot_does_not_replace_scene_location_or_mutate_authority() {
    // Arrange
    let (world, walker) = scene();
    let before = world.clone();
    // Act
    let location = project(&world, &walker, 2);
    // Assert
    assert_eq!(location.position, (2272.0, 4528.0));
    assert_eq!(location.label(), "试炼幻境[17,70]");
    assert_eq!(world, before);
}

#[test]
fn unplaced_wrong_map_new_teleport_and_invalid_scene_position_use_new_baseline() {
    for case in 0..4 {
        // Arrange
        let (world, mut walker) = scene();
        match case {
            0 => walker.have_pos = false,
            1 => walker.last_map = "杭州城".into(),
            2 => walker.applied_placement_revision = 1,
            _ => walker.pos.x = f32::NAN,
        }
        // Act
        let location = project(&world, &walker, 2);
        // Assert
        assert_eq!(location.position, (6090.0, 7145.0));
        assert_eq!(location.label(), "试炼幻境[47,111]");
    }
}

#[test]
fn grid_coordinate_boundaries_do_not_round_into_the_next_cell() {
    for (point, label) in [
        ((127.99, 63.99), "试炼幻境[0,0]"),
        ((128.0, 64.0), "试炼幻境[1,1]"),
        ((-1.0, 70000.0), "试炼幻境[0,1023]"),
    ] {
        // Arrange
        let (world, mut walker) = scene();
        walker.pos = Vec2::new(point.0, point.1);
        // Act
        let location = project(&world, &walker, 2);
        // Assert
        assert_eq!(location.label(), label);
    }
}

#[test]
fn minimap_crop_and_marker_use_the_same_position_as_the_top_bar() {
    // Arrange
    let (world, walker) = scene();
    let location = project(&world, &walker, 2);
    // Act
    let map = location
        .minimap((640.0, 640.0), (10240.0, 10240.0), 0)
        .unwrap();
    let marker = map.point(location.position);
    // Assert
    assert_eq!(map.source_origin, (62.0, 223.0));
    assert_eq!(marker, (80.0, 60.0));
    assert_eq!(location.label(), "试炼幻境[17,70]");
    assert_ne!(
        map.point((world.char.x as f32, world.char.y as f32)),
        marker
    );
}

#[test]
fn full_map_and_edge_crops_preserve_the_actual_world_point() {
    for (state, origin, size, point) in [
        (0, (480.0, 520.0), (160.0, 120.0), (160.0, 120.0)),
        (1, (320.0, 400.0), (320.0, 240.0), (320.0, 240.0)),
        (2, (0.0, 0.0), (640.0, 640.0), (320.0, 240.0)),
    ] {
        // Arrange
        let location = HudLocation {
            map: "map".into(),
            position: (10240.0, 10240.0),
            search: None,
        };
        // Act
        let projection = location
            .minimap((640.0, 640.0), (10240.0, 10240.0), state)
            .unwrap();
        // Assert
        assert_eq!(projection.source_origin, origin);
        assert_eq!(projection.source_size, size);
        assert_eq!(projection.point(location.position), point);
    }
}

#[test]
fn invalid_map_geometry_is_not_rendered_as_a_fabricated_one_pixel_map() {
    for (image, world) in [
        ((0.0, 640.0), (10240.0, 10240.0)),
        ((640.0, 640.0), (10240.0, 0.0)),
        ((f32::NAN, 640.0), (10240.0, 10240.0)),
        ((640.0, 640.0), (f32::INFINITY, 10240.0)),
    ] {
        // Arrange
        let location = HudLocation {
            map: "map".into(),
            position: (1.0, 1.0),
            search: None,
        };
        // Act
        let projection = location.minimap(image, world, 0);
        // Assert
        assert!(projection.is_none());
    }
}

#[test]
fn minimap_click_maps_back_to_the_world_point_it_shows() {
    // Arrange
    let (world, walker) = scene();
    let location = project(&world, &walker, 2);
    let map = location
        .minimap((640.0, 640.0), (10240.0, 10240.0), 0)
        .unwrap();
    let marker = map.point(location.position);

    // Act
    let point = map.world_point(marker);

    // Assert
    assert!((point.0 - location.position.0).abs() < 0.01);
    assert!((point.1 - location.position.1).abs() < 0.01);
}

#[test]
fn small_source_map_images_stay_at_the_smallest_minimap_size() {
    for (image, expected) in [
        ((160.0, 120.0), (160.0, 120.0)),
        ((120.0, 90.0), (160.0, 120.0)),
        ((161.0, 120.0), (320.0, 240.0)),
    ] {
        // Arrange
        let location = HudLocation {
            map: "map".into(),
            position: (100.0, 100.0),
            search: None,
        };
        // Act
        let projection = location.minimap(image, (1024.0, 1024.0), 1).unwrap();
        // Assert
        assert_eq!(projection.size, expected);
    }
}
