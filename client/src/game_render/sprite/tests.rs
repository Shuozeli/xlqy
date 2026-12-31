use super::*;

#[test]
fn frame_identity_is_a_package_uri_with_direction_action_and_geometry() {
    // Arrange
    let descriptor = SpriteDescriptor {
        frame_base: "sprite/enemies/hero".into(),
        fw: 64.0,
        fh: 96.0,
        dirs: 8,
        frames: 4,
        frame_ms: 100,
        actions: vec![xlqy_core::SpriteAction {
            name: "跑步".into(),
            frames: 6,
            frame_ms: 80,
            frame_base: "sprite/enemies/herorun".into(),
            fw: 80.0,
            fh: 100.0,
            cx: 39.0,
            cy: 70.0,
            dirs: 4,
            first_frame_offset_y_by_direction: Vec::new(),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Act
    let url = frame_url(&descriptor, 9, Some("跑步"), 0.16).unwrap();

    // Assert
    assert_eq!(
        url,
        "xlqy://generated/sprite/enemies/herorun/1/2/80/100/6/4.png"
    );
    assert_eq!(
        frame_geometry(&descriptor, Some("跑步")),
        FrameGeometry {
            fw: 80.0,
            fh: 100.0,
            cx: 39.0,
            cy: 70.0,
            dirs: 4,
        }
    );
}

#[test]
fn player_and_mount_frames_are_package_composites_not_server_routes() {
    // Arrange
    let player = SpriteDescriptor {
        frame_base: "player/taoist-female".into(),
        extra: "cloth=2&weapon=4".into(),
        fw: 320.0,
        fh: 240.0,
        dirs: 8,
        frames: 10,
        ..Default::default()
    };
    let mount = SpriteDescriptor {
        frame_base: "mount/道士-3-女".into(),
        extra: "cloth=2&weapon=4".into(),
        fw: 320.0,
        fh: 240.0,
        dirs: 8,
        frames: 10,
        ..Default::default()
    };

    // Act
    let player_url = frame_url_with_override(&player, 2, None, 0.0, Some(3)).unwrap();
    let mount_url = frame_url_with_override(&mount, 2, Some("骑行"), 0.0, Some(3)).unwrap();

    // Assert
    assert_eq!(
        player_url,
        "xlqy://generated/player/taoist-female/0/2/3/2/4.png"
    );
    assert_eq!(
        mount_url,
        "xlqy://generated/mount/taoist/3/female/run/2/3/2/4.png"
    );
}

#[test]
fn unqualified_or_absolute_frame_bases_fail_closed() {
    // Arrange
    let descriptor = |frame_base: &str| SpriteDescriptor {
        frame_base: frame_base.into(),
        fw: 64.0,
        fh: 64.0,
        dirs: 1,
        frames: 1,
        sheet_width: 64,
        sheet_height: 64,
        cell_width: 64,
        cell_height: 64,
        ..Default::default()
    };
    let legacy = descriptor("sprite/hero");
    let absolute = descriptor("http://game.example.test/sprite/enemies/hero");

    // Act
    let urls = [
        frame_url(&legacy, 0, None, 0.0),
        frame_url(&absolute, 0, None, 0.0),
        sheet_frame_with_override(&legacy, 0, None, 0.0, Some(0)).map(|frame| frame.url),
        sheet_frame_with_override(&absolute, 0, None, 0.0, Some(0)).map(|frame| frame.url),
    ];

    // Assert
    assert!(urls.iter().all(Option::is_none));
}

#[test]
fn remote_actor_frame_uses_one_sheet_and_a_deterministic_gpu_crop() {
    // Arrange
    let descriptor = SpriteDescriptor {
        frame_base: "sprite/enemies/stand123".into(),
        fw: 64.0,
        fh: 96.0,
        dirs: 8,
        frames: 4,
        frame_ms: 100,
        actions: vec![xlqy_core::SpriteAction {
            name: "跑步".into(),
            frame_base: "sprite/enemies/run456".into(),
            frames: 6,
            frame_ms: 80,
            fw: 80.0,
            fh: 100.0,
            dirs: 4,
            sheet_width: 240,
            sheet_height: 200,
            cell_width: 40,
            cell_height: 50,
            ..Default::default()
        }],
        ..Default::default()
    };

    // Act
    let frame = sheet_frame_with_override(&descriptor, 5, Some("跑步"), 0.0, Some(2))
        .expect("remote sheet frame");

    // Assert
    assert_eq!(frame.url, "xlqy://sheet/enemies/run456.png");
    assert_eq!(frame.rect.min, bevy::math::Vec2::new(80.0, 50.0));
    assert_eq!(frame.rect.max, bevy::math::Vec2::new(120.0, 100.0));
}

#[test]
fn same_stem_enemy_and_pet_request_distinct_source_categories() {
    // Arrange: generated enemy and pet atlases can share a hash-like stem
    // while containing different bytes. The descriptor must retain source.
    let descriptor = |category: &str| SpriteDescriptor {
        frame_base: format!("sprite/{category}/00baff85d5a8acab5b70"),
        fw: 64.0,
        fh: 64.0,
        dirs: 1,
        frames: 1,
        sheet_width: 64,
        sheet_height: 64,
        cell_width: 64,
        cell_height: 64,
        ..Default::default()
    };
    let enemy = descriptor("enemies");
    let pet = descriptor("pets");

    // Act
    let enemy_sheet = sheet_frame_with_override(&enemy, 0, None, 0.0, Some(0)).unwrap();
    let pet_sheet = sheet_frame_with_override(&pet, 0, None, 0.0, Some(0)).unwrap();
    let enemy_crop = frame_url(&enemy, 0, None, 0.0).unwrap();
    let pet_crop = frame_url(&pet, 0, None, 0.0).unwrap();

    // Assert
    assert_eq!(enemy_sheet.url, "xlqy://sheet/enemies/00baff85d5a8acab5b70.png");
    assert_eq!(pet_sheet.url, "xlqy://sheet/pets/00baff85d5a8acab5b70.png");
    assert!(enemy_crop.starts_with("xlqy://generated/sprite/enemies/00baff85d5a8acab5b70/"));
    assert!(pet_crop.starts_with("xlqy://generated/sprite/pets/00baff85d5a8acab5b70/"));
}

#[test]
fn malformed_category_qualified_sheet_does_not_fall_back_to_an_enemy() {
    // Arrange
    let descriptor = SpriteDescriptor {
        frame_base: "sprite/unknown/00baff85d5a8acab5b70".into(),
        fw: 64.0,
        fh: 64.0,
        dirs: 1,
        frames: 1,
        sheet_width: 64,
        sheet_height: 64,
        cell_width: 64,
        cell_height: 64,
        ..Default::default()
    };

    // Act
    let frame = sheet_frame_with_override(&descriptor, 0, None, 0.0, Some(0));

    // Assert
    assert!(frame.is_none());
}

#[test]
fn oversized_atlas_keeps_the_per_frame_package_crop() {
    // Arrange
    let descriptor = SpriteDescriptor {
        frame_base: "sprite/enemies/widestrip".into(),
        fw: 320.0,
        fh: 240.0,
        dirs: 1,
        frames: 80,
        sheet_width: 25_600,
        sheet_height: 240,
        cell_width: 320,
        cell_height: 240,
        ..Default::default()
    };

    // Act
    let frame = sheet_frame_with_override(&descriptor, 0, None, 0.0, Some(79));

    // Assert
    assert!(frame.is_none());
    assert!(frame_url_with_override(&descriptor, 0, None, 0.0, Some(79)).is_some());
}

#[test]
fn player_compositor_never_masquerades_as_a_static_sheet() {
    // Arrange
    let descriptor = SpriteDescriptor {
        frame_base: "player/taoist-female".into(),
        fw: 320.0,
        fh: 240.0,
        dirs: 8,
        frames: 10,
        ..Default::default()
    };

    // Act
    let frame = sheet_frame_with_override(&descriptor, 0, None, 0.0, Some(0));

    // Assert
    assert!(frame.is_none());
}

#[test]
fn a_cut_frame_keeps_the_feet_and_the_size_of_what_it_shows() {
    // Arrange: a 320 x 240 frame of which 50 x 100 pixels are kept.
    let whole = FrameGeometry { fw: 320.0, fh: 240.0, cx: 159.0, cy: 158.0, dirs: 8 };
    let cut = CutCell { kept: [135, 57, 50, 100], size: [100, 200], split: false, files: 1 };

    // Act
    let drawn = cut_geometry(whole, cut);

    // Assert: the kept box starts 24 left of and 101 above the feet.
    let expected = FrameGeometry { fw: 50.0, fh: 100.0, cx: 24.0, cy: 101.0, dirs: 8 };
    assert_eq!(drawn, expected);
}

#[test]
fn the_original_set_draws_whole_frames() {
    // Arrange
    let descriptor = SpriteDescriptor {
        frame_base: "sprite/npcs/0a".into(),
        fw: 320.0,
        fh: 240.0,
        cx: 159.0,
        cy: 158.0,
        dirs: 8,
        ..Default::default()
    };

    // Act
    let drawn = drawn_geometry(&descriptor, None);

    // Assert
    assert_eq!(drawn, frame_geometry(&descriptor, None));
}
