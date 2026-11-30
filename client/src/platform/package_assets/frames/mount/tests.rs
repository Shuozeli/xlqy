use super::*;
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
            std::env::temp_dir().join(format!("xlqy-native-mount-{}-{serial}", std::process::id()));
        std::fs::create_dir_all(root.join("mounts/sheets")).unwrap();
        for (name, color) in [
            ("mount", Rgba([0, 255, 0, 255])),
            ("clothes", Rgba([255, 0, 0, 255])),
            ("weapon", Rgba([0, 0, 255, 255])),
        ] {
            let atlas = RgbaImage::from_pixel(20, 8, color);
            let mut png = Cursor::new(Vec::new());
            DynamicImage::ImageRgba8(atlas)
                .write_to(&mut png, ImageFormat::Png)
                .unwrap();
            std::fs::write(
                root.join(format!("mounts/sheets/{name}.png")),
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

fn layer(name: &'static str) -> Layer {
    Layer {
        sheet: match name {
            "mount" => "/static/mounts/sheets/mount.png",
            "clothes" => "/static/mounts/sheets/clothes.png",
            "weapon" => "/static/mounts/sheets/weapon.png",
            _ => panic!("unknown fixture layer"),
        },
        frame_width: 2,
        frame_height: 1,
        center_x: 0,
        center_y: 0,
    }
}

fn rider_action(order: &'static [&'static str]) -> RiderAction {
    RiderAction {
        clothes: layer("clothes"),
        weapon: layer("weapon"),
        equipment_clothes: &[],
        equipment_weapons: &[],
        weapon_effects: &[],
        orders: order,
    }
}

#[test]
fn mount_uri_round_trips_source_identity_and_low_byte_equipment() {
    // Arrange
    let source = "mount/道士-8-女";

    // Act
    let key = MountFrameKey::from_source_base(source, Some("骑行"), 10, 12, 257, 256).unwrap();
    let uri = key.uri();
    let parsed = MountFrameKey::parse(&uri).unwrap();

    // Assert
    assert_eq!(
        uri,
        "xlqy://generated/mount/taoist/8/female/run/2/2/1/0.png"
    );
    assert_eq!(parsed, key);
}

#[test]
fn mount_uri_rejects_noncanonical_or_unqualified_identity() {
    // Arrange
    let malformed = [
        "xlqy://generated/mount/taoist/08/female/run/2/2/1/0.png",
        "xlqy://generated/mount/taoist/8/female/run/8/2/1/0.png",
        "xlqy://generated/mount/taoist/8/female/run/2/2/0/0.png",
        "xlqy://generated/mount/taoist/8/female/run/2/2/1/0.png?x=1",
        "xlqy://generated/mount/taoist/8/female/attack/2/2/1/0.png",
    ];

    // Act
    let results = malformed.map(MountFrameKey::parse);
    let unqualified = MountFrameKey::from_source_base("mount/道士-8", None, 0, 0, 1, 0);

    // Assert
    assert!(results.iter().all(Result::is_err));
    assert!(unqualified.is_err());
}

#[test]
fn source_layer_order_changes_visible_mount_frame_pixel() {
    // Arrange
    let fixture = Fixture::new();
    const STAND: &[&str] = &["210"; 80];
    const RUN: &[&str] = &["021"; 80];
    let mounts = [MountVisual {
        key: "武士/001",
        stand: layer("mount"),
        run: layer("mount"),
    }];
    let riders = [RiderVisual {
        key: "武士/男",
        stand: rider_action(STAND),
        run: rider_action(RUN),
    }];
    let stand =
        MountFrameKey::from_source_base("mount/武士-1-男", Some("骑站"), 1, 2, 1, 1).unwrap();
    let run = MountFrameKey::from_source_base("mount/武士-1-男", Some("骑行"), 1, 2, 1, 1).unwrap();

    // Act
    let stand = render::render_png(&fixture.package, &stand, &mounts, &riders).unwrap();
    let run = render::render_png(&fixture.package, &run, &mounts, &riders).unwrap();
    let stand = image::load_from_memory_with_format(&stand, ImageFormat::Png)
        .unwrap()
        .into_rgba8();
    let run = image::load_from_memory_with_format(&run, ImageFormat::Png)
        .unwrap()
        .into_rgba8();

    // Assert
    assert_eq!(stand.dimensions(), (2, 1));
    assert_eq!(stand.get_pixel(0, 0), &Rgba([255, 0, 0, 255]));
    assert_eq!(run.get_pixel(0, 0), &Rgba([0, 0, 255, 255]));
}

#[test]
fn zero_weapon_omits_weapon_layer_even_when_source_order_lists_it_last() {
    // Arrange
    let fixture = Fixture::new();
    const ORDER: &[&str] = &["201"; 80];
    let mounts = [MountVisual {
        key: "武士/001",
        stand: layer("mount"),
        run: layer("mount"),
    }];
    let riders = [RiderVisual {
        key: "武士/男",
        stand: rider_action(ORDER),
        run: rider_action(ORDER),
    }];
    let key = MountFrameKey::from_source_base("mount/武士-1-男", Some("骑站"), 0, 0, 1, 0).unwrap();

    // Act
    let png = render::render_png(&fixture.package, &key, &mounts, &riders).unwrap();
    let image = image::load_from_memory_with_format(&png, ImageFormat::Png)
        .unwrap()
        .into_rgba8();

    // Assert
    assert_eq!(image.dimensions(), (2, 1));
    assert_eq!(image.get_pixel(0, 0), &Rgba([255, 0, 0, 255]));
}
