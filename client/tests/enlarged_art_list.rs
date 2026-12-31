//! The list of enlarged pictures that the build writes for 系统设置 界面图片.

#[path = "../../build_support/enlarged_art.rs"]
mod enlarged_art;

use std::path::{Path, PathBuf};

fn write(root: &Path, name: &str, bytes: &[u8]) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes.resize(30, 0);
    bytes
}

/// The three kinds of WebP file: plain, lossless and with transparency.
fn webp(kind: &[u8; 4], width: u32, height: u32) -> Vec<u8> {
    let mut bytes = [&b"RIFF\0\0\0\0WEBP"[..], kind, &[0; 4]].concat();
    match kind {
        b"VP8 " => {
            bytes.extend([0; 6]);
            bytes.extend((width as u16).to_le_bytes());
            bytes.extend((height as u16).to_le_bytes());
        }
        b"VP8L" => {
            bytes.push(0x2f);
            bytes.extend((width - 1 | (height - 1) << 14).to_le_bytes());
        }
        _ => {
            bytes.extend([0; 4]);
            bytes.extend(&(width - 1).to_le_bytes()[..3]);
            bytes.extend(&(height - 1).to_le_bytes()[..3]);
        }
    }
    bytes.resize(30, 0);
    bytes
}

fn folder(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("xlqy-enlarged-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    root
}

fn list(root: &Path) -> String {
    let out = root.join("list.rs");
    let layers = root.join("layers.rs");
    enlarged_art::write_list(&root.join("assets"), &out, &layers);
    let layers = std::fs::read_to_string(layers).unwrap();
    std::fs::read_to_string(out).unwrap() + &layers
}

#[test]
fn each_copy_is_listed_by_its_original_and_kind() {
    // Arrange
    let root = folder("kinds");
    for (name, copy, bytes) in [
        ("ui/a", "webp", webp(b"VP8 ", 600, 400)),
        ("ui/b", "webp", webp(b"VP8L", 600, 400)),
        ("ui/c", "webp", webp(b"VP8X", 600, 400)),
        ("ui/d", "png", png(600, 400)),
    ] {
        write(&root, &format!("assets/{name}.png"), &png(300, 200));
        write(&root, &format!("assets/hd/{name}.{copy}"), &bytes);
    }

    // Act
    let list = list(&root);

    // Assert
    let entries = r#"[("ui/a.png", 1), ("ui/b.png", 1), ("ui/c.png", 1), ("ui/d.png", 0)]"#;
    assert!(list.contains(entries), "{list}");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
#[should_panic(expected = "not the shape")]
fn a_webp_copy_of_another_shape_stops_the_build() {
    // Arrange
    let root = folder("shape");
    write(&root, "assets/ui/a.png", &png(300, 200));
    write(&root, "assets/hd/ui/a.webp", &webp(b"VP8X", 600, 402));

    // Act
    list(&root);
}

#[test]
#[should_panic(expected = "two enlarged copies")]
fn a_picture_with_two_copies_stops_the_build() {
    // Arrange
    let root = folder("twice");
    write(&root, "assets/ui/a.png", &png(300, 200));
    write(&root, "assets/hd/ui/a.webp", &webp(b"VP8X", 600, 400));
    write(&root, "assets/hd/ui/a.png", &png(600, 400));

    // Act
    list(&root);
}

#[test]
fn a_cut_sheet_is_listed_with_its_box_and_not_as_a_picture() {
    // Arrange: 2 x 2 cells of 40 x 30; the box 14 x 16 became 17 x 20.
    let root = folder("cut");
    write(&root, "assets/pets/sheets/0a.png", &png(80, 60));
    write(
        &root,
        "assets/hd/pets/sheets/0a.webp",
        &webp(b"VP8X", 34, 40),
    );
    let cells = r#"{"pets/sheets/0a.png": {"cell": [40, 30], "box": [13, 6, 14, 16]}}"#;
    write(&root, "assets/hd/cells.json", cells.as_bytes());

    // Act
    let list = list(&root);

    // Assert
    assert!(list.contains("ENLARGED: &[(&str, u8)] = &[]"), "{list}");
    assert!(
        list.contains(r#"[("pets/sheets/0a.png", [13, 6, 14, 16], [17, 20], false, 1)]"#),
        "{list}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_sheet_split_by_direction_is_one_entry() {
    // Arrange: 2 x 2 cells of 40 x 30, each direction a file of its own.
    let root = folder("split");
    write(&root, "assets/pets/sheets/0a.png", &png(80, 60));
    for direction in 0..2 {
        let name = format!("assets/hd/pets/sheets/0a_{direction}.webp");
        write(&root, &name, &webp(b"VP8X", 34, 20));
    }
    let cells = r#"{"pets/sheets/0a.png": {"cell": [40, 30], "box": [13, 6, 14, 16]}}"#;
    write(&root, "assets/hd/cells.json", cells.as_bytes());

    // Act
    let list = list(&root);

    // Assert
    assert!(list.contains("ENLARGED: &[(&str, u8)] = &[]"), "{list}");
    assert!(
        list.contains(r#"[("pets/sheets/0a.png", [13, 6, 14, 16], [17, 20], true, 1)]"#),
        "{list}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_redrawn_sheet_may_be_a_block_picture_alone() {
    // Arrange: 2 x 2 cells of 40 x 30; the box 14 x 16 became 17 x 20.
    let root = folder("redrawn");
    write(&root, "assets/npcs/sheets/0a.png", &png(80, 60));
    write(&root, "assets/bc/npcs/sheets/0a.xbp", &xbp(2, 2, 17, 20));
    let cells = r#"{"npcs/sheets/0a.png": {"cell": [40, 30], "box": [13, 6, 14, 16]}}"#;
    write(&root, "assets/hd/cells.json", cells.as_bytes());

    // Act
    let list = list(&root);

    // Assert
    assert!(
        list.contains(r#"[("npcs/sheets/0a.png", [13, 6, 14, 16], [17, 20], false, 2)]"#),
        "{list}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn an_effect_is_listed_with_its_memory_and_a_map_picture_by_its_jpeg() {
    // Arrange
    let root = folder("effects");
    write(&root, "assets/skills/a_f000.png", &png(30, 20));
    write(
        &root,
        "assets/hd/skills/a_f000.webp",
        &webp(b"VP8X", 60, 40),
    );
    write(&root, "assets/hd/effects.json", br#"{"skills/a": 700}"#);
    let jpeg = [&b"\xff\xd8\xff\xc0\0\x11\x08\0\x14\0\x1e"[..], &[0; 30]].concat();
    write(&root, "assets/maps/m.jpg", &jpeg);
    write(&root, "assets/hd/maps/m.webp", &webp(b"VP8 ", 60, 40));

    // Act
    let list = list(&root);

    // Assert
    assert!(list.contains(r#"[("skills/a", [700, 700])]"#), "{list}");
    assert!(
        list.contains(r#"[("maps/m.jpg", 1), ("skills/a_f000.png", 1)]"#),
        "{list}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
#[should_panic(expected = "no size for skills/a")]
fn an_effect_without_its_memory_stops_the_build() {
    // Arrange
    let root = folder("unsized");
    write(&root, "assets/skills/a_f000.png", &png(30, 20));
    write(
        &root,
        "assets/hd/skills/a_f000.webp",
        &webp(b"VP8X", 60, 40),
    );

    // Act
    list(&root);
}

#[test]
fn player_and_mount_layers_are_listed_with_their_files() {
    // Arrange: a glow in one file, a mount with a file for each direction.
    let root = folder("layers");
    write(&root, "assets/player/a/glow.png", &png(20, 80));
    write(
        &root,
        "assets/hd/player/a/glow.webp",
        &webp(b"VP8X", 40, 160),
    );
    write(&root, "assets/mounts/sheets/m_1.png", &png(40, 64));
    for direction in 0..8 {
        let name = format!("assets/hd/mounts/sheets/m_1_{direction}.webp");
        write(&root, &name, &webp(b"VP8X", 50, 10));
    }
    write(&root, "assets/player/effects/c.png", &png(30, 20));
    write(
        &root,
        "assets/hd/player/effects/c.webp",
        &webp(b"VP8X", 30, 20),
    );

    // Act
    let list = list(&root);

    // Assert
    let parts: Vec<_> = (0..8)
        .map(|part| format!("hd/mounts/sheets/m_1_{part}.webp"))
        .collect();
    let expected = [
        format!("(\"mounts/sheets/m_1.png\", &{parts:?})"),
        r#"("player/a/glow.png", &["hd/player/a/glow.webp"])"#.to_owned(),
        r#"ENLARGED: &[(&str, u8)] = &[("player/effects/c.png", 1)]"#.to_owned(),
    ];
    for entry in expected {
        assert!(list.contains(&entry), "{entry} is not in {list}");
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
#[should_panic(expected = "has not 2/1 the size")]
fn a_player_layer_of_another_scale_stops_the_build() {
    // Arrange
    let root = folder("scale");
    write(&root, "assets/player/a/glow.png", &png(20, 80));
    write(
        &root,
        "assets/hd/player/a/glow.webp",
        &webp(b"VP8X", 60, 240),
    );

    // Act
    list(&root);
}

/// An `.xbp` header (`package_assets/blocks`): the grid and the size of a frame.
fn xbp(columns: u16, rows: u16, width: u16, height: u16) -> Vec<u8> {
    let sides = [columns, rows, width, height].map(u16::to_le_bytes);
    [&b"XBP1"[..], &sides.concat()].concat()
}

#[test]
fn a_world_picture_is_listed_with_its_block_pictures() {
    // Arrange: an effect of four times the size, a sheet of 1.25 times.
    let root = folder("blocks");
    write(&root, "assets/skills/a_f000.png", &png(30, 20));
    write(
        &root,
        "assets/hd/skills/a_f000.webp",
        &webp(b"VP8X", 120, 80),
    );
    write(&root, "assets/hd/effects.json", br#"{"skills/a": 38400}"#);
    write(&root, "assets/bc/skills/a_f000.xbp", &xbp(1, 1, 120, 80));
    write(&root, "assets/bc/effects.json", br#"{"skills/a": 9600}"#);
    write(&root, "assets/pets/sheets/0a.png", &png(80, 160));
    write(
        &root,
        "assets/hd/pets/sheets/0a.webp",
        &webp(b"VP8X", 50, 100),
    );
    let cells = br#"{"pets/sheets/0a.png": {"cell": [40, 40], "box": [2, 2, 20, 20]}}"#;
    write(&root, "assets/hd/cells.json", cells);
    write(&root, "assets/bc/pets/sheets/0a.xbp", &xbp(2, 4, 25, 25));

    // Act
    let list = list(&root);

    // Assert
    assert!(list.contains(r#"[("skills/a_f000.png", 2)]"#), "{list}");
    assert!(list.contains(r#"[("skills/a", [38400, 9600])]"#), "{list}");
    assert!(
        list.contains(r#"[2, 2, 20, 20], [25, 25], false, 2)]"#),
        "{list}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
#[should_panic(expected = "is not made from the enlarged picture")]
fn an_old_block_picture_stops_the_build() {
    // Arrange
    let root = folder("old-blocks");
    write(&root, "assets/tiles/a.png", &png(64, 32));
    write(&root, "assets/hd/tiles/a.webp", &webp(b"VP8X", 256, 128));
    write(&root, "assets/bc/tiles/a.xbp", &xbp(1, 1, 128, 64));

    // Act
    list(&root);
}
