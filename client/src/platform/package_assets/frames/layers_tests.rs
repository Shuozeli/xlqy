//! Real frames of both picture sets, side by side.

use super::mount::MountFrameKey;
use super::player::PlayerFrameKey;
use super::DecodedSheet;
use crate::net::local_assets::PackageAssets;
use crate::package_assets::{AssetError, AssetReference, PackageRead};
use image::RgbaImage;
use std::sync::Arc;

/// The art folder; its sheets are decoded whole, as in the client.
struct Art(PackageAssets);

impl PackageRead for Art {
    fn read(&self, reference: AssetReference<'_>) -> Result<Vec<u8>, AssetError> {
        self.0.read(reference)
    }

    fn decoded_sheet(&self, reference: AssetReference<'_>) -> Option<Arc<DecodedSheet>> {
        Some(Arc::new(
            DecodedSheet::decode(&self.0.read(reference).ok()?).ok()?,
        ))
    }
}

fn package() -> Art {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    Art(PackageAssets::from_entries(&assets, &[]).unwrap())
}

/// How much of the two drawings covers the same place (0 to 1), and how far
/// their centres are apart in pixels of the original.
fn compare(original: &RgbaImage, enlarged: &RgbaImage) -> (f32, f32) {
    let (width, height) = original.dimensions();
    let filter = image::imageops::FilterType::Triangle;
    let smaller = image::imageops::resize(enlarged, width, height, filter);
    let (mut both, mut either) = (0.0, 0.0);
    let mut sums = [[0.0f32; 3]; 2];
    for (one, other) in original.enumerate_pixels().zip(smaller.pixels()) {
        let (x, y, one) = one;
        let alpha = [one.0[3], other.0[3]].map(f32::from);
        both += alpha[0].min(alpha[1]);
        either += alpha[0].max(alpha[1]);
        for (sum, alpha) in sums.iter_mut().zip(alpha) {
            *sum = [
                sum[0] + alpha,
                sum[1] + alpha * x as f32,
                sum[2] + alpha * y as f32,
            ];
        }
    }
    let [one, other] = sums.map(|[all, x, y]| [x / all, y / all]);
    (both / either, (one[0] - other[0]).hypot(one[1] - other[1]))
}

fn same_place(original: &RgbaImage, enlarged: &RgbaImage) -> bool {
    let (overlap, apart) = compare(original, enlarged);
    overlap > 0.75 && apart < 1.0
}

fn player_keys() -> Vec<PlayerFrameKey> {
    let variants = ["warrior", "taoist", "mage"]
        .iter()
        .flat_map(|name| ["male", "female"].map(|sex| format!("{name}-{sex}")));
    let mut keys = Vec::new();
    for variant in variants {
        for action in ["站立", "跑步", "攻01", "法术", "跳跃", "死亡"] {
            for (direction, frame, cloth, weapon) in [(0, 0, 1, 1), (3, 4, 7, 10), (7, 9, 11, 3)] {
                let key =
                    PlayerFrameKey::new(&variant, Some(action), direction, frame, cloth, weapon);
                keys.push(key.unwrap().with_weapon_class(3));
            }
        }
    }
    keys
}

#[test]
fn an_enlarged_player_stands_where_the_original_does_at_twice_the_size() {
    // Arrange: every frame whose enlarged sheets are in the art folder.
    let package = package();
    let pairs = player_keys()
        .into_iter()
        .map(|key| (key.clone(), key.enlarged()));

    // Act
    let wrong: Vec<_> = pairs
        .filter(|(small, large)| small != large)
        .filter_map(|(small, large)| {
            let original = small.render_rgba(&package).ok()?;
            let enlarged = large.render_rgba(&package).unwrap();
            let right = enlarged.dimensions() == (640, 480) && same_place(&original, &enlarged);
            (!right).then(|| (large.uri(), compare(&original, &enlarged)))
        })
        .collect();

    // Assert
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn an_enlarged_rider_sits_where_the_original_does() {
    // Arrange
    let package = package();
    let mut keys = Vec::new();
    for profession in ["武士", "道士", "法师"] {
        for (mount, gender, action, direction, frame) in [
            (1, "男", "骑站", 0, 0),
            (5, "女", "骑行", 3, 4),
            (10, "男", "骑行", 7, 9),
        ] {
            let key = MountFrameKey::new(profession, mount, gender, action, direction, frame, 4, 5);
            keys.push(key.unwrap().with_weapon_class(3));
        }
    }

    // Act
    let wrong: Vec<_> = keys
        .into_iter()
        .map(|key| (key.clone(), key.enlarged()))
        .filter(|(small, large)| small != large)
        .filter_map(|(small, large)| {
            let original = small.render_rgba(&package).unwrap();
            let enlarged = large.render_rgba(&package).unwrap();
            let expected = [original.width(), original.height()].map(|side| (side * 5 + 2) / 4);
            let sized = [enlarged.width(), enlarged.height()] == expected;
            let right = sized && same_place(&original, &enlarged);
            (!right).then(|| (large.uri(), compare(&original, &enlarged)))
        })
        .collect();

    // Assert
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn an_enlarged_key_is_read_back_from_its_address() {
    // Arrange
    let player = PlayerFrameKey::new("mage-male", Some("跑步"), 2, 3, 1, 0)
        .unwrap()
        .enlarged();
    let mount = MountFrameKey::new("武士", 1, "男", "骑行", 2, 3, 1, 0)
        .unwrap()
        .enlarged();

    // Act
    let read = (
        PlayerFrameKey::parse(&player.uri()),
        MountFrameKey::parse(&mount.uri()),
    );

    // Assert
    assert_eq!(read, (Ok(player), Ok(mount)));
}
