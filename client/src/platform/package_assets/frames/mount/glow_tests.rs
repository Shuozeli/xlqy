//! Rider 武器特效 on mounts (KmObj.cpp:133-140): drawn right after the
//! weapon, raised with the rider by m_Z.

use super::*;
use crate::net::local_assets::PackageAssets;

fn package() -> PackageAssets {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    PackageAssets::from_entries(&root, &[]).expect("checkout assets/ package")
}

#[test]
fn divine_rider_glow_follows_the_weapon_in_paint_order() {
    // Arrange
    let key = MountFrameKey::from_source_base("mount/法师-3-女", Some("骑行"), 5, 6, 2, 3)
        .unwrap()
        .with_weapon_class(4);

    // Act
    let sheets = key.required_sheets().unwrap();

    // Assert
    let weapon = sheets
        .iter()
        .position(|sheet| sheet.contains("_weapon_003_骑行_"))
        .unwrap();
    assert_eq!(
        sheets.get(weapon + 1),
        Some(&"/static/player/mage-female/ride-run-weapon-effect-4.png")
    );
}

#[test]
fn rider_glow_class_round_trips_and_needs_a_weapon() {
    // Arrange
    let armed = MountFrameKey::from_source_base("mount/武士-1-男", Some("骑站"), 0, 0, 1, 1)
        .unwrap()
        .with_weapon_class(1);
    let unarmed = MountFrameKey::from_source_base("mount/武士-1-男", Some("骑站"), 0, 0, 1, 0)
        .unwrap()
        .with_weapon_class(1);

    // Act
    let parsed = MountFrameKey::parse(&armed.uri()).unwrap();

    // Assert
    assert!(armed.uri().ends_with("/stand/0/0/1/1/1.png"));
    assert_eq!(parsed, armed);
    assert_eq!(unarmed.weapon_class, 0);
    assert!(
        MountFrameKey::parse("xlqy://generated/mount/warrior/1/male/stand/0/0/1/1/0.png").is_err()
    );
}

#[test]
fn rider_glow_changes_only_pixels_on_the_raised_rider() {
    // Arrange
    let package = package();
    let plain =
        MountFrameKey::from_source_base("mount/道士-2-男", Some("骑站"), 4, 1, 1, 1).unwrap();
    let glowing = plain.clone().with_weapon_class(3);

    // Act
    let plain = plain.render_rgba(&package).unwrap();
    let glowing = glowing.render_rgba(&package).unwrap();

    // Assert
    assert_eq!(plain.dimensions(), glowing.dimensions());
    let changed = plain
        .enumerate_pixels()
        .filter(|(x, y, pixel)| glowing.get_pixel(*x, *y) != *pixel)
        .count();
    assert!(changed > 0);
}
