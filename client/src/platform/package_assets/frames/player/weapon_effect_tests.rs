//! Source 武器特效 composition (KmNpc.cpp:2052-2064, KmObj.cpp:118-140).

use super::render::{compose_with_manifest, plan_with_manifest};
use super::*;
use crate::net::local_assets::PackageAssets;

fn package() -> PackageAssets {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    PackageAssets::from_entries(&root, &[]).expect("checkout assets/ package")
}

fn sheets(key: &PlayerFrameKey) -> Vec<&'static str> {
    plan_with_manifest(key, PLAYER_VARIANTS)
        .unwrap()
        .into_iter()
        .map(|layer| layer.sheet)
        .collect()
}

#[test]
fn divine_weapon_glow_is_planned_directly_after_the_weapon_layer() {
    // Arrange
    let key = PlayerFrameKey::new("warrior-male", Some("跑步"), 3, 4, 1, 1)
        .unwrap()
        .with_weapon_class(4);

    // Act
    let planned = sheets(&key);

    // Assert
    let weapon = planned
        .iter()
        .position(|sheet| *sheet == "player/warrior-male/run-weapon.png")
        .unwrap();
    assert_eq!(
        planned.get(weapon + 1),
        Some(&"player/warrior-male/run-weapon-effect-4.png")
    );
}

#[test]
fn glow_needs_a_weapon_and_a_source_action_image() {
    // Arrange
    let unarmed = PlayerFrameKey::new("mage-female", None, 0, 0, 1, 0).unwrap();
    let sitting = PlayerFrameKey::new("mage-female", Some("打坐"), 0, 0, 1, 2).unwrap();
    let dying = PlayerFrameKey::new("mage-female", Some("死亡"), 0, 0, 1, 2).unwrap();

    // Act
    let classes = [unarmed, sitting, dying].map(|key| key.with_weapon_class(3).weapon_class);

    // Assert
    assert_eq!(classes, [0, 0, 0]);
}

#[test]
fn glow_class_round_trips_through_the_frame_uri() {
    // Arrange
    let key = PlayerFrameKey::new("taoist-female", Some("攻02"), 7, 9, 3, 5)
        .unwrap()
        .with_weapon_class(2);

    // Act
    let uri = key.uri();
    let parsed = PlayerFrameKey::parse(&uri).unwrap();

    // Assert
    assert!(uri.ends_with("/7/9/3/5/2.png"), "{uri}");
    assert_eq!(parsed, key);
}

#[test]
fn noncanonical_glow_classes_are_rejected() {
    // Arrange
    let uris = [
        // A zero class is spelled by omitting the segment.
        "xlqy://generated/player/warrior-male/0/0/0/1/1/0.png",
        // No weapon, so no glow.
        "xlqy://generated/player/warrior-male/0/0/0/1/0/4.png",
        // Class 5 has no source image.
        "xlqy://generated/player/warrior-male/0/0/0/1/1/5.png",
    ];

    // Act
    let results = uris.map(PlayerFrameKey::parse);

    // Assert
    assert!(results
        .iter()
        .all(|result| matches!(result, Err(PlayerFrameError::InvalidKey))));
}

#[test]
fn composed_glow_only_adds_pixels_inside_its_declared_frame() {
    // Arrange
    let package = package();
    let plain = PlayerFrameKey::new("warrior-female", None, 2, 5, 1, 1).unwrap();
    let glowing = plain.clone().with_weapon_class(4);
    let action = PLAYER_VARIANTS
        .iter()
        .find(|variant| variant.name == "warrior-female")
        .and_then(|variant| variant.actions.iter().find(|action| action.name == "站立"))
        .unwrap();
    let [width, height, left, top] = action.weapon_effects[3].layer.frames[2 * 10 + 5];

    // Act
    let plain = compose_with_manifest(&package, &plain, PLAYER_VARIANTS).unwrap();
    let glowing = compose_with_manifest(&package, &glowing, PLAYER_VARIANTS).unwrap();

    // Assert
    let changed: Vec<_> = plain
        .enumerate_pixels()
        .filter(|(x, y, pixel)| glowing.get_pixel(*x, *y) != *pixel)
        .map(|(x, y, _)| (i64::from(x), i64::from(y)))
        .collect();
    assert!(!changed.is_empty());
    assert!(changed
        .iter()
        .all(|(x, y)| (left..left + width).contains(x) && (top..top + height).contains(y)));
}
