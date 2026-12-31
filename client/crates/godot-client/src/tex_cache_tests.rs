use super::decode::fallback_relative;
use super::*;

#[test]
fn map_object_source_image_reference_resolves_under_img() {
    // Arrange
    let key = "/png/source/image/物件/亭子/001_f000.png";

    // Act
    let rel = fallback_relative(key);

    // Assert
    assert_eq!(rel.as_deref(), Some("img/物件/亭子/001_f000.png"));
}

#[test]
fn map_source_tile_reference_resolves_under_tiles() {
    // Arrange
    let key = "/png/source/tile/杭州城/0001.png";

    // Act
    let rel = fallback_relative(key);

    // Assert
    assert_eq!(rel.as_deref(), Some("tiles/杭州城/0001.png"));
}

#[test]
fn map_effect_frames_keep_their_exported_source_path() {
    // Arrange: portals and 聚气 effects are map objects with magic frames.
    let key = "/png/source/magic/效果/传送/传送门_f000.png";

    // Act
    let rel = fallback_relative(key);

    // Assert
    assert_eq!(
        rel.as_deref(),
        Some("png/source/magic/效果/传送/传送门_f000.png")
    );
}

#[test]
fn package_keys_keep_their_paths() {
    // Arrange
    let keys = [
        "assets/ui/items/vending-sign_f000.png",
        "/static/img/a.png",
        "img/b.png",
    ];

    // Act
    let rels = keys.map(fallback_relative);

    // Assert
    assert_eq!(
        rels,
        [
            Some("ui/items/vending-sign_f000.png".to_owned()),
            Some("img/a.png".to_owned()),
            Some("img/b.png".to_owned()),
        ]
    );
}

#[test]
fn source_reference_leaving_the_package_is_rejected() {
    // Arrange
    let key = "/png/source/image/../../secret.png";

    // Act
    let rel = fallback_relative(key);

    // Assert
    assert_eq!(rel, None);
}

#[test]
fn map_object_key_decodes_from_the_exported_image() {
    // Arrange: an unpacked assets/ tree holding the exported `img/` frame.
    let root = std::env::temp_dir().join(format!(
        "xlqy-tex-cache-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let dir = root.join("img").join("物件").join("亭子");
    std::fs::create_dir_all(&dir).unwrap();
    image::RgbaImage::from_pixel(3, 2, image::Rgba([10, 20, 30, 255]))
        .save(dir.join("001_f000.png"))
        .unwrap();
    let store = NativeAssetStore::new(None, Some(&root));

    // Act
    let decoded = decode_one(&store, "/png/source/image/物件/亭子/001_f000.png");

    // Assert
    let _ = std::fs::remove_dir_all(&root);
    let decoded = decoded.expect("map object frame decodes");
    assert_eq!((decoded.width, decoded.height), (3, 2));
}

#[test]
fn the_visible_box_holds_every_pixel_with_alpha() {
    // Arrange: an 8 x 6 frame with pixels at (2, 1), (6, 3) and (4, 4).
    let mut pixels = vec![0u8; 8 * 6 * 4];
    for (x, y) in [(2, 1), (6, 3), (4, 4)] {
        pixels[(y * 8 + x) * 4 + 3] = 1;
    }

    // Act
    let visible = visible_box(&pixels, 8);

    // Assert
    assert_eq!(visible, Some([2, 1, 7, 5]));
}

#[test]
fn an_empty_frame_has_no_visible_box() {
    // Arrange
    let pixels = vec![0u8; 8 * 6 * 4];

    // Act
    let visible = visible_box(&pixels, 8);

    // Assert
    assert_eq!(visible, None);
}
