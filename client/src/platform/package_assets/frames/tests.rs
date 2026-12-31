use super::{FrameError, SpriteFrameKey};
use crate::net::local_assets::PackageAssets;
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    root: PathBuf,
    package: PackageAssets,
}

impl Fixture {
    fn new() -> Self {
        let serial = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("xlqy-native-frame-{}-{serial}", std::process::id()));
        std::fs::create_dir_all(root.join("enemies/sheets")).unwrap();
        std::fs::create_dir_all(root.join("pets/sheets")).unwrap();
        for (category, red) in [("enemies", 10), ("pets", 90)] {
            let mut atlas = RgbaImage::new(4, 4);
            for y in 0..4 {
                for x in 0..4 {
                    atlas.put_pixel(x, y, Rgba([red + x as u8, y as u8, 0, 255]));
                }
            }
            let mut png = Cursor::new(Vec::new());
            DynamicImage::ImageRgba8(atlas)
                .write_to(&mut png, ImageFormat::Png)
                .unwrap();
            std::fs::write(
                root.join(format!("{category}/sheets/same.png")),
                png.into_inner(),
            )
            .unwrap();
        }
        let package = PackageAssets::from_entries(&root, &[]).unwrap();
        Self { root, package }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).unwrap();
    }
}

#[test]
fn category_qualified_frame_key_round_trips_without_a_query() {
    // Arrange
    let source_base = "sprite/enemies/same";

    // Act
    let key = SpriteFrameKey::from_source_base(source_base, 1, 1, 240, 180, 2, 2).unwrap();
    let uri = key.uri();
    let parsed = SpriteFrameKey::parse(&uri).unwrap();

    // Assert
    assert_eq!(
        uri,
        "xlqy://generated/sprite/enemies/same/1/1/240/180/2/2.png"
    );
    assert_eq!(parsed, key);
    assert!(!uri.contains('?'));
}

#[test]
fn an_enlarged_frame_is_the_same_grid_place_of_the_sheet_under_hd() {
    // Arrange: 2 x 2 cells cut to 3 x 5 enlarged pixels, the last one green.
    let mut sheet = image::RgbaImage::new(6, 10);
    for (x, y) in (3..6).flat_map(|x| (5..10).map(move |y| (x, y))) {
        sheet.put_pixel(x, y, image::Rgba([0, 255, 0, 255]));
    }
    let png = super::encode_png(sheet).unwrap();
    struct Package(Vec<u8>);
    impl super::PackageRead for Package {
        fn read(&self, reference: super::AssetReference<'_>) -> Result<Vec<u8>, super::AssetError> {
            let path = crate::package_assets::relative_path(reference)?;
            assert_eq!(path, "hd/npcs/sheets/same.webp");
            Ok(self.0.clone())
        }
    }
    let key = SpriteFrameKey::new("npcs", "same", 1, 1, 320, 240, 2, 2)
        .unwrap()
        .enlarged(false);

    // Act
    let uri = key.uri();
    let parsed = SpriteFrameKey::parse(&uri).unwrap();
    let frame = parsed.render_rgba(&Package(png)).unwrap();

    // Assert
    assert_eq!(
        uri,
        "xlqy://generated/sprite/hd/npcs/same/1/1/320/240/2/2.png"
    );
    assert_eq!(frame.dimensions(), (3, 5));
    assert!(frame.pixels().all(|pixel| pixel.0 == [0, 255, 0, 255]));
}

#[test]
fn parser_rejects_ambiguous_or_unqualified_frame_keys() {
    // Arrange
    let malformed = [
        "xlqy://generated/sprite/same/1/1/240/180/2/2.png",
        "xlqy://generated/sprite/unknown/same/1/1/240/180/2/2.png",
        "xlqy://generated/sprite/pets/../1/1/240/180/2/2.png",
        "xlqy://generated/sprite/pets/same/01/1/240/180/2/2.png",
        "xlqy://generated/sprite/pets/same/1/1/240/180/2/2.png?x=1",
        "xlqy://generated/sprite/pets/same/1/1/240/180/2/2.jpg",
        "https://game.example/sprite/pets/same?d=1",
    ];

    // Act
    let results = malformed.map(SpriteFrameKey::parse);

    // Assert
    assert!(results
        .iter()
        .all(|result| matches!(result, Err(FrameError::InvalidKey))));
    assert!(SpriteFrameKey::from_source_base("sprite/same", 0, 0, 2, 2, 2, 2).is_err());
    assert!(SpriteFrameKey::from_source_base(
        "https://game.example/sprite/pets/same",
        0,
        0,
        2,
        2,
        2,
        2
    )
    .is_err());
}

#[test]
fn renderer_crops_the_declared_grid_and_keeps_same_stem_categories_distinct() {
    // Arrange
    let fixture = Fixture::new();
    let enemy = SpriteFrameKey::new("enemies", "same", 1, 1, 240, 180, 2, 2).unwrap();
    let pet = SpriteFrameKey::new("pets", "same", 1, 1, 240, 180, 2, 2).unwrap();

    // Act
    let enemy_bytes = SpriteFrameKey::parse(&enemy.uri())
        .unwrap()
        .render_png(&fixture.package)
        .unwrap();
    let pet_bytes = SpriteFrameKey::parse(&pet.uri())
        .unwrap()
        .render_png(&fixture.package)
        .unwrap();
    let enemy_image = image::load_from_memory_with_format(&enemy_bytes, ImageFormat::Png)
        .unwrap()
        .into_rgba8();
    let pet_image = image::load_from_memory_with_format(&pet_bytes, ImageFormat::Png)
        .unwrap()
        .into_rgba8();

    // Assert
    assert_eq!(enemy_image.dimensions(), (2, 2));
    assert_eq!(enemy_image.get_pixel(0, 0), &Rgba([12, 2, 0, 255]));
    assert_eq!(pet_image.get_pixel(0, 0), &Rgba([92, 2, 0, 255]));
    assert_ne!(enemy_bytes, pet_bytes);
}

#[test]
fn renderer_uses_logical_geometry_when_grid_does_not_divide_atlas() {
    // Arrange
    let fixture = Fixture::new();
    let key = SpriteFrameKey::new("enemies", "same", 1, 1, 2, 2, 3, 2).unwrap();

    // Act
    let bytes = key.render_png(&fixture.package).unwrap();
    let image = image::load_from_memory_with_format(&bytes, ImageFormat::Png)
        .unwrap()
        .into_rgba8();

    // Assert
    assert_eq!(image.dimensions(), (2, 2));
    assert_eq!(image.get_pixel(0, 0), &Rgba([12, 2, 0, 255]));
}

#[test]
fn renderer_rejects_oversize_and_out_of_range_frames() {
    // Arrange
    let fixture = Fixture::new();
    let oversized = SpriteFrameKey::new("pets", "same", 0, 0, 4097, 2, 0, 0);
    let out_of_range = SpriteFrameKey::new("pets", "same", 2, 0, 2, 2, 2, 2).unwrap();

    // Act
    let cropped = out_of_range.render_png(&fixture.package);

    // Assert
    assert!(matches!(oversized, Err(FrameError::InvalidGeometry)));
    assert!(matches!(cropped, Err(FrameError::OutOfRange)));
}
