use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

#[path = "../../../../client/src/runtime_config/resource_urls/scene_images.rs"]
mod client_scene_images;

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "xlqy-map-audit-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(root.join("maps")).unwrap();
        Self(root)
    }
    fn png(&self, relative: &str) {
        let path = self.0.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]))
            .save(path)
            .unwrap();
    }
    fn map(
        &self,
        filename: &str,
        tile_base: &str,
        sprite: &str,
        tile_index: u16,
        sprite_index: u32,
    ) {
        let mut b = flatbuffers::FlatBufferBuilder::new();
        let name = b.create_string("test map");
        let base = b.create_string(tile_base);
        let tile = b.create_string("a");
        let tiles = b.create_vector(&[tile]);
        let indices = b.create_vector(&[tile_index]);
        let sprite = b.create_string(sprite);
        let sprites = b.create_vector(&[sprite]);
        let object = p::MapSceneObject::create(
            &mut b,
            &p::MapSceneObjectArgs {
                sprite_index,
                ..Default::default()
            },
        );
        let objects = b.create_vector(&[object]);
        let map = p::S2cMapResource::create(
            &mut b,
            &p::S2cMapResourceArgs {
                map: Some(name),
                tile_base: Some(base),
                tile_columns: 1,
                tile_rows: 1,
                tile_names: Some(tiles),
                tile_indices: Some(indices),
                sprite_names: Some(sprites),
                scene_objects: Some(objects),
                ..Default::default()
            },
        );
        let wrapper = p::S2cWrapper::create(
            &mut b,
            &p::S2cWrapperArgs {
                msg_type: p::AnyS2c::S2cMapResource,
                msg: Some(map.as_union_value()),
            },
        );
        b.finish_size_prefixed(wrapper, None);
        std::fs::write(self.0.join("maps").join(filename), b.finished_data()).unwrap();
    }
    fn complete(&self) {
        self.png("tiles/source/a.png");
        self.png("img/tree.png");
        self.map(
            "map.fbs",
            "assets/tiles/source",
            "/png/source/image/tree.png",
            1,
            0,
        );
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn valid_bundle_decodes_all_unique_dependencies_and_records_identity() {
    // Arrange
    let fixture = Fixture::new();
    fixture.complete();
    // Act
    let report = run(&fixture.0).unwrap();
    // Assert
    assert!(report.passed());
    assert_eq!(report.images.len(), 2);
    assert_eq!(report.maps[0].sha256.len(), 64);
    assert_eq!(report.images["img/tree.png"].dimensions, Some((2, 2)));
    assert_eq!(
        report.images["img/tree.png"].sha256.as_ref().unwrap().len(),
        64
    );
}

#[test]
fn missing_image_fails_even_when_other_directory_has_the_leaf() {
    // Arrange
    let fixture = Fixture::new();
    fixture.complete();
    fixture.map(
        "map.fbs",
        "assets/tiles/wrong",
        "/png/source/image/tree.png",
        1,
        0,
    );
    // Act
    let report = run(&fixture.0).unwrap();
    // Assert
    assert!(!report.passed());
    assert!(report.images["tiles/wrong/a.png"]
        .error
        .as_ref()
        .unwrap()
        .starts_with("read:"));
}

#[test]
fn corrupt_existing_png_is_not_a_pass() {
    // Arrange
    let fixture = Fixture::new();
    fixture.complete();
    std::fs::write(fixture.0.join("img/tree.png"), b"not a PNG").unwrap();
    // Act
    let report = run(&fixture.0).unwrap();
    // Assert
    assert!(!report.passed());
    assert!(report.images["img/tree.png"]
        .error
        .as_ref()
        .unwrap()
        .starts_with("PNG decode:"));
}

#[test]
fn lfs_pointer_is_reported_as_unmaterialized_not_generated_art_failure() {
    // Arrange
    let fixture = Fixture::new();
    fixture.complete();
    std::fs::write(
        fixture.0.join("img/tree.png"),
        b"version https://git-lfs.github.com/spec/v1\noid sha256:0123\nsize 99\n",
    )
    .unwrap();
    // Act
    let report = run(&fixture.0).unwrap();
    // Assert
    assert!(!report.passed());
    assert_eq!(
        report.images["img/tree.png"].error.as_deref(),
        Some("Git LFS pointer: image bytes are not materialized")
    );
}

#[test]
fn indices_are_checked_separately_from_existing_files() {
    // Arrange
    let fixture = Fixture::new();
    fixture.complete();
    fixture.map(
        "map.fbs",
        "assets/tiles/source",
        "assets/img/tree.png",
        2,
        1,
    );
    // Act
    let report = run(&fixture.0).unwrap();
    // Assert
    assert!(!report.passed());
    assert_eq!(
        report.maps[0].errors,
        [
            "tile dictionary index out of range",
            "scene sprite dictionary index out of range"
        ]
    );
    assert!(report.images.values().all(|image| image.error.is_none()));
}

#[test]
fn tile_zero_sentinel_is_allowed() {
    // Arrange
    let fixture = Fixture::new();
    fixture.complete();
    fixture.map(
        "map.fbs",
        "assets/tiles/source",
        "assets/img/tree.png",
        0,
        0,
    );
    // Act
    let report = run(&fixture.0).unwrap();
    // Assert
    assert!(report.passed());
}

#[test]
fn malformed_frame_is_retained_as_failure() {
    // Arrange
    let fixture = Fixture::new();
    fixture.complete();
    std::fs::write(fixture.0.join("maps/broken.fbs"), b"invalid").unwrap();
    // Act
    let report = run(&fixture.0).unwrap();
    // Assert
    assert!(!report.passed());
    assert!(report.errors[0].starts_with("broken.fbs:"));
    assert_eq!(report.maps.len(), 1);
}

#[test]
fn duplicate_map_names_fail_closed() {
    // Arrange
    let fixture = Fixture::new();
    fixture.complete();
    fixture.map(
        "duplicate.fbs",
        "assets/tiles/source",
        "assets/img/tree.png",
        1,
        0,
    );
    // Act
    let report = run(&fixture.0).unwrap();
    // Assert
    assert!(!report.passed());
    assert_eq!(report.errors, ["duplicate map name test map"]);
}

#[test]
fn empty_catalogue_is_not_vacuous_success() {
    // Arrange
    let fixture = Fixture::new();
    // Act
    let report = run(&fixture.0).unwrap();
    // Assert
    assert!(!report.passed());
    assert_eq!(report.errors, ["no typed maps found"]);
}

#[test]
fn mapping_preserves_source_tile_image_and_magic_identity() {
    // Arrange
    let cases = [
        ("/png/source/image/a.png", "img/a.png"),
        ("assets/img/a.png", "img/a.png"),
        ("/png/source/tile/a.png", "tiles/a.png"),
        ("/png/source/magic/a.png", "png/source/magic/a.png"),
    ];
    // Act
    let actual: Vec<_> = cases
        .iter()
        .map(|(input, _)| relative(input).unwrap())
        .collect();
    // Assert
    assert_eq!(actual, cases.map(|(_, expected)| expected));
}

#[test]
fn unsafe_and_external_references_fail_without_fetching_or_traversal() {
    // Arrange
    let inputs = [
        "assets/../secret.png",
        "https://example.com/x.png",
        "a%2fb",
        "a\\b",
        "",
        "assets/./x.png",
        "assets//x.png",
    ];
    // Act
    let actual: Vec<_> = inputs
        .iter()
        .map(|input| relative(input).is_err())
        .collect();
    // Assert
    assert!(actual.iter().all(|error| *error));
}

#[test]
fn audit_paths_match_actual_client_resolver() {
    // Arrange
    let inputs = [
        "/png/source/tile/七星洞/0085_f000.png",
        "png/source/tile/武陵源/1096_f000.png",
        "assets/tiles/杭州城/a.png",
        "/png/source/image/动画/荷花/003_f000.png",
        "/png/source/magic/儒家/a.png",
    ];
    // Act
    let resolved: Vec<_> = inputs
        .iter()
        .map(|input| {
            (
                relative(input).unwrap(),
                client_scene_images::static_image_url("https://static.test/beta", input),
            )
        })
        .collect();
    // Assert
    for (local, remote) in resolved {
        assert_eq!(remote, format!("https://static.test/beta/assets/{local}"));
    }
}
