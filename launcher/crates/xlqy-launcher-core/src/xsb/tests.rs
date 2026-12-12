use std::sync::atomic::Ordering;

use super::*;

fn quiet(_: &str) {}

/// A content tree with `(assets-relative path, bytes)` files.
fn content(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (relative, bytes) in files {
        let path = dir.path().join("assets").join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    dir
}

const ICONS: Family = Family {
    name: "icons",
    dir: "skills/",
    recursive: false,
    grouping: Grouping::One,
    max_file_bytes: 64,
    suffix: "_icon.png",
};
const UI: Family = Family {
    name: "ui",
    dir: "ui/",
    recursive: true,
    grouping: Grouping::One,
    max_file_bytes: 64,
    suffix: ".png",
};
const UI_AREAS: Family = Family {
    grouping: Grouping::BySubdir,
    ..UI
};
const FX: Family = Family {
    name: "fx",
    dir: "skills/",
    recursive: false,
    grouping: Grouping::ByFrameSet,
    max_file_bytes: 64,
    suffix: ".png",
};

fn read_pack(out: &Path, name: &str) -> Vec<(String, Vec<u8>)> {
    let bytes = fs::read(out.join(name)).unwrap();
    decode_pack(&bytes)
        .unwrap()
        .into_iter()
        .map(|(p, b)| (p, b.to_vec()))
        .collect()
}

#[test]
fn packs_hold_the_small_files_of_each_family_byte_for_byte() {
    // Arrange
    let dir = content(&[
        ("skills/b_icon.png", b"\x89PNG icon b"),
        ("skills/a_icon.png", b"\x89PNG icon a"),
        ("ui/hud/frame.png", b"\x89PNG frame"),
    ]);
    let out = dir.path().join(XSB_DIR);

    // Act
    let report = pack_families(dir.path(), &out, &[ICONS, UI], None, &quiet).unwrap();

    // Assert
    assert_eq!((report.packs, report.files), (2, 3));
    assert_eq!(
        read_pack(&out, "icons.xsb"),
        vec![
            ("skills/a_icon.png".into(), b"\x89PNG icon a".to_vec()),
            ("skills/b_icon.png".into(), b"\x89PNG icon b".to_vec())
        ]
    );
    assert_eq!(
        read_pack(&out, "ui.xsb"),
        vec![("ui/hud/frame.png".into(), b"\x89PNG frame".to_vec())]
    );
}

#[test]
fn the_list_names_each_pack_and_its_members() {
    // Arrange
    let dir = content(&[
        ("skills/a_icon.png", b"a"),
        ("ui/x.png", b"x"),
        ("ui/d/y.png", b"y"),
    ]);
    let out = dir.path().join(XSB_DIR);

    // Act
    pack_families(dir.path(), &out, &[ICONS, UI], None, &quiet).unwrap();

    // Assert
    let list = fs::read_to_string(out.join(INDEX_FILE)).unwrap();
    assert_eq!(list, format!("{INDEX_HEADER}\npack icons.xsb\nskills/a_icon.png\npack ui.xsb\nui/d/y.png\nui/x.png\n"));
}

#[test]
fn large_files_other_suffixes_json_and_subdirectories_of_a_flat_family_stay_loose() {
    // Arrange
    let big = vec![7u8; 65];
    let dir = content(&[
        ("skills/a_icon.png", b"a"),
        ("skills/big_icon.png", &big),
        ("skills/a.png", b"frame"),
        ("skills/fx/f000_icon.png", b"nested"),
        ("skills/x_icon.png.json", b"{}"),
    ]);
    let out = dir.path().join(XSB_DIR);

    // Act
    pack_families(dir.path(), &out, &[ICONS], None, &quiet).unwrap();

    // Assert
    let members: Vec<String> = read_pack(&out, "icons.xsb")
        .into_iter()
        .map(|(p, _)| p)
        .collect();
    assert_eq!(members, vec!["skills/a_icon.png".to_string()]);
}

#[test]
fn a_family_with_no_files_writes_no_pack() {
    // Arrange
    let dir = content(&[("ui/x.png", b"x")]);
    let out = dir.path().join(XSB_DIR);

    // Act
    let report = pack_families(dir.path(), &out, &[ICONS, UI], None, &quiet).unwrap();

    // Assert
    assert_eq!(report.packs, 1);
    assert!(!out.join("icons.xsb").exists());
}

#[test]
fn split_keeps_packs_under_the_limit() {
    // Arrange
    let members = vec![
        ("a".to_string(), 40),
        ("b".to_string(), 40),
        ("c".to_string(), 40),
        ("d".to_string(), 200),
    ];

    // Act
    let parts = split(members, 100);

    // Assert
    let names: Vec<Vec<&str>> = parts
        .iter()
        .map(|p| p.iter().map(|m| m.0.as_str()).collect())
        .collect();
    assert_eq!(names, vec![vec!["a", "b"], vec!["c"], vec!["d"]]);
}

#[test]
fn cancel_stops_the_packing_and_removes_its_output() {
    // Arrange
    let dir = content(&[("ui/x.png", b"x")]);
    let out = dir.path().join(XSB_DIR);
    let progress = Progress::default();
    progress.cancel.store(true, Ordering::Relaxed);

    // Act
    let result = pack_families(dir.path(), &out, &[UI], Some(&progress), &quiet);

    // Assert
    assert_eq!(kind_of(&result.unwrap_err()), Kind::Cancelled);
    assert!(!out.exists());
}

#[test]
fn packing_replaces_an_older_output() {
    // Arrange
    let dir = content(&[("ui/x.png", b"new")]);
    let out = dir.path().join(XSB_DIR);
    fs::create_dir_all(&out).unwrap();
    fs::write(out.join("stale.xsb"), b"old").unwrap();

    // Act
    pack_families(dir.path(), &out, &[UI], None, &quiet).unwrap();

    // Assert
    assert!(!out.join("stale.xsb").exists());
    assert_eq!(
        read_pack(&out, "ui.xsb"),
        vec![("ui/x.png".into(), b"new".to_vec())]
    );
}

#[test]
fn malformed_packs_are_rejected() {
    // Arrange
    let dir = content(&[("ui/x.png", b"xyz")]);
    let out = dir.path().join(XSB_DIR);
    pack_families(dir.path(), &out, &[UI], None, &quiet).unwrap();
    let good = fs::read(out.join("ui.xsb")).unwrap();
    let mut bad_magic = good.clone();
    bad_magic[0] = b'Y';

    // Act
    let answers = [
        decode_pack(&good[..good.len() - 1]).is_err(),
        decode_pack(&bad_magic).is_err(),
        decode_pack(b"XSB1").is_err(),
    ];

    // Assert
    assert_eq!(answers, [true, true, true]);
}

#[test]
fn member_paths_must_be_plain_relative_paths() {
    // Arrange
    let paths = [
        "ui/a.png",
        "ui/图标.png",
        "",
        "/ui/a.png",
        "ui/../a.png",
        "ui//a.png",
        "ui\\a.png",
        "ui/a.json",
        "ui/a%2f.png",
    ];

    // Act
    let answers: Vec<bool> = paths.iter().map(|p| safe_member_path(p)).collect();

    // Assert
    assert_eq!(
        answers,
        [true, true, false, false, false, false, false, false, false]
    );
}

#[test]
fn pack_version_skips_a_tree_without_assets() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let progress = Progress::default();

    // Act
    pack_version(dir.path(), &progress, &quiet).unwrap();

    // Assert
    assert!(!index_path(dir.path()).exists());
}

#[test]
fn subdirectory_grouping_packs_each_area_and_leaves_top_level_files_loose() {
    // Arrange
    let dir = content(&[
        ("ui/top.png", b"t"),
        ("ui/game-hud/a.png", b"a"),
        ("ui/game-hud/deep/b.png", b"b"),
        ("ui/cursors/c.png", b"c"),
    ]);
    let out = dir.path().join(XSB_DIR);

    // Act
    pack_families(dir.path(), &out, &[UI_AREAS], None, &quiet).unwrap();

    // Assert
    let list = fs::read_to_string(out.join(INDEX_FILE)).unwrap();
    assert_eq!(list, format!("{INDEX_HEADER}\npack ui-cursors.xsb\nui/cursors/c.png\npack ui-game-hud.xsb\nui/game-hud/a.png\nui/game-hud/deep/b.png\n"));
}

#[test]
fn frame_set_grouping_packs_each_set_of_numbered_frames() {
    // Arrange
    let dir = content(&[
        ("skills/abc_f000.png", b"0"),
        ("skills/abc_f001.png", b"1"),
        ("skills/ui_cooldown_d1_f000.png", b"c"),
        ("skills/abc_icon.png", b"i"),
        ("skills/abc.wav", b"w"),
        ("skills/abc_fx.png", b"x"),
    ]);
    let out = dir.path().join(XSB_DIR);

    // Act
    pack_families(dir.path(), &out, &[FX], None, &quiet).unwrap();

    // Assert
    let list = fs::read_to_string(out.join(INDEX_FILE)).unwrap();
    assert_eq!(list, format!("{INDEX_HEADER}\npack fx-abc.xsb\nskills/abc_f000.png\nskills/abc_f001.png\npack fx-ui_cooldown_d1.xsb\nskills/ui_cooldown_d1_f000.png\n"));
}

#[test]
fn pack_names_keep_only_safe_characters() {
    // Arrange
    let names = ["game-hud", "a b", "图标", "x.y"];

    // Act
    let stems: Vec<String> = names.iter().map(|n| pack_stem(n)).collect();

    // Assert
    assert_eq!(stems, ["game-hud", "a_b", "__", "x_y"]);
}
