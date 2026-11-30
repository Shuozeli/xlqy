use super::render::render_with_manifest;
use super::*;
use crate::net::local_assets::PackageAssets;
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

const BODY_FRAMES: [[i64; 4]; 16] = [[2, 2, 10, 20]; 16];
const WEAPON_FRAMES: [[i64; 4]; 16] = [[2, 2, 11, 20]; 16];
const BODY: &[BaseLayer] = &[
    BaseLayer {
        kind: LayerKind::Clothes,
        layer: Layer {
            sheet: "player/warrior-male/base.png",
            cell_width: 2,
            cell_height: 2,
            frames: &BODY_FRAMES,
        },
    },
    BaseLayer {
        kind: LayerKind::Weapon,
        layer: Layer {
            sheet: "player/warrior-male/base-weapon.png",
            cell_width: 2,
            cell_height: 2,
            frames: &WEAPON_FRAMES,
        },
    },
    BaseLayer {
        kind: LayerKind::Shadow,
        layer: Layer {
            sheet: "player/warrior-male/shadow.png",
            cell_width: 2,
            cell_height: 2,
            frames: &BODY_FRAMES,
        },
    },
];
const CLOTHES: &[EquipmentLayer] = &[EquipmentLayer {
    id: 2,
    layer: Layer {
        sheet: "player/warrior-male/cloth-2.png",
        cell_width: 2,
        cell_height: 2,
        frames: &BODY_FRAMES,
    },
}];
const WEAPONS: &[EquipmentLayer] = &[EquipmentLayer {
    id: 3,
    layer: Layer {
        sheet: "player/warrior-male/weapon-3.png",
        cell_width: 2,
        cell_height: 2,
        frames: &WEAPON_FRAMES,
    },
}];
const CLOTHES_WEAPON: &[LayerKind] = &[LayerKind::Clothes, LayerKind::Weapon];
const WEAPON_CLOTHES: &[LayerKind] = &[LayerKind::Weapon, LayerKind::Clothes];
const CLOTHES_SHADOW: &[LayerKind] = &[LayerKind::Clothes, LayerKind::Shadow];
const STAND_ORDERS: &[&[LayerKind]] = &[
    CLOTHES_WEAPON,
    CLOTHES_WEAPON,
    CLOTHES_WEAPON,
    WEAPON_CLOTHES,
    CLOTHES_WEAPON,
    CLOTHES_WEAPON,
    CLOTHES_WEAPON,
    CLOTHES_WEAPON,
    CLOTHES_WEAPON,
    CLOTHES_WEAPON,
    CLOTHES_WEAPON,
    CLOTHES_WEAPON,
    CLOTHES_WEAPON,
    CLOTHES_WEAPON,
    CLOTHES_WEAPON,
    CLOTHES_WEAPON,
];
const EMOTE_ORDERS: &[&[LayerKind]] = &[CLOTHES_SHADOW; 16];
const ACTIONS: &[Action] = &[
    Action {
        name: "站立",
        frames_per_direction: 2,
        layer_orders: STAND_ORDERS,
        base_layers: BODY,
        clothes: CLOTHES,
        weapons: WEAPONS,
        weapon_effects: &[],
    },
    Action {
        name: "打坐",
        frames_per_direction: 2,
        layer_orders: EMOTE_ORDERS,
        base_layers: BODY,
        clothes: CLOTHES,
        weapons: WEAPONS,
        weapon_effects: &[],
    },
];
const VARIANTS: &[Variant] = &[Variant {
    name: "warrior-male",
    actions: ACTIONS,
}];

const SIT_REUSE_FRAMES: [[i64; 4]; 80] = {
    let mut frames = [[2, 2, 10, 20]; 80];
    frames[1] = [2, 2, 25, 30];
    frames[10] = [2, 2, 40, 50];
    frames
};
const SIT_REUSE_LAYER: Layer = Layer {
    sheet: "player/warrior-female/sit-clothes-007.png",
    cell_width: 2,
    cell_height: 2,
    frames: &SIT_REUSE_FRAMES,
};
const SIT_REUSE_BASE: &[BaseLayer] = &[BaseLayer {
    kind: LayerKind::Clothes,
    layer: SIT_REUSE_LAYER,
}];
const SIT_REUSE_CLOTHES: &[EquipmentLayer] = &[EquipmentLayer {
    id: 7,
    layer: SIT_REUSE_LAYER,
}];
const SIT_REUSE_ORDER: &[LayerKind] = &[LayerKind::Clothes];
const SIT_REUSE_ORDERS: &[&[LayerKind]] = &[SIT_REUSE_ORDER; 8];
const SIT_REUSE_ACTIONS: &[Action] = &[Action {
    name: "打坐",
    frames_per_direction: 1,
    layer_orders: SIT_REUSE_ORDERS,
    base_layers: SIT_REUSE_BASE,
    clothes: SIT_REUSE_CLOTHES,
    weapons: &[],
    weapon_effects: &[],
}];
const SIT_REUSE_VARIANTS: &[Variant] = &[Variant {
    name: "warrior-female",
    actions: SIT_REUSE_ACTIONS,
}];

struct Fixture {
    root: PathBuf,
    package: PackageAssets,
}

impl Fixture {
    fn new() -> Self {
        let serial = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "xlqy-native-player-{}-{serial}",
            std::process::id()
        ));
        let dir = root.join("player/warrior-male");
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["base", "base-weapon", "cloth-2", "weapon-3", "shadow"] {
            let mut atlas = RgbaImage::new(4, 16);
            for y in 0..16 {
                for x in 0..4 {
                    let rgba = match name {
                        "base" => [100 + x as u8, y as u8, 0, 255],
                        "base-weapon" => [255, 255, 0, 255],
                        "cloth-2" => [0, x as u8, y as u8, 255],
                        "weapon-3" => [0, 0, 255, 255],
                        "shadow" => [20, 20, 20, 255],
                        _ => unreachable!(),
                    };
                    atlas.put_pixel(x, y, Rgba(rgba));
                }
            }
            let mut output = Cursor::new(Vec::new());
            DynamicImage::ImageRgba8(atlas)
                .write_to(&mut output, ImageFormat::Png)
                .unwrap();
            std::fs::write(dir.join(format!("{name}.png")), output.into_inner()).unwrap();
        }
        let package = PackageAssets::from_entries(&root, &[]).unwrap();
        Self { root, package }
    }

    fn add_sit_reuse_sheet(&self) {
        let dir = self.root.join("player/warrior-female");
        std::fs::create_dir_all(&dir).unwrap();
        let mut atlas = RgbaImage::new(20, 16);
        for y in 0..16 {
            for x in 0..20 {
                atlas.put_pixel(x, y, Rgba([y as u8, x as u8, 0, 255]));
            }
        }
        let mut output = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(atlas)
            .write_to(&mut output, ImageFormat::Png)
            .unwrap();
        std::fs::write(dir.join("sit-clothes-007.png"), output.into_inner()).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).unwrap();
    }
}

fn decoded(bytes: &[u8]) -> RgbaImage {
    image::load_from_memory_with_format(bytes, ImageFormat::Png)
        .unwrap()
        .into_rgba8()
}

#[test]
fn player_key_round_trips_action_and_equipment_without_query_parameters() {
    // Arrange
    let key =
        PlayerFrameKey::from_source_base("player/warrior-male", Some("打坐"), 1, 2, 11, 3).unwrap();

    // Act
    let uri = key.uri();
    let parsed = PlayerFrameKey::parse(&uri).unwrap();

    // Assert
    assert_eq!(parsed, key);
    assert!(uri.starts_with("xlqy://generated/player/warrior-male/1"));
    assert!(!uri.contains('?'));
}

#[test]
fn player_key_rejects_malformed_paths_and_noncanonical_numbers() {
    // Arrange
    let invalid = [
        "xlqy://generated/player/warrior-male/0/0/0/1/0.png?x=1",
        "xlqy://generated/player/warrior-male/0/00/0/1/0.png",
        "xlqy://generated/player/warrior-male/1zz/0/0/1/0.png",
        "xlqy://generated/player/warrior-male/0/0/0/1/0.jpg",
        "xlqy://generated/player/../0/0/0/1/0.png",
    ];

    // Act
    let results = invalid.map(PlayerFrameKey::parse);

    // Assert
    assert!(results
        .iter()
        .all(|result| matches!(result, Err(PlayerFrameError::InvalidKey))));
    assert!(PlayerFrameKey::from_source_base("/sprite/warrior-male", None, 0, 0, 1, 0).is_err());
}

#[test]
fn player_compositor_uses_equipment_then_declared_layer_order() {
    // Arrange
    let fixture = Fixture::new();
    let forward = PlayerFrameKey::new("warrior-male", None, 0, 0, 2, 3).unwrap();
    let reversed = PlayerFrameKey::new("warrior-male", None, 1, 1, 2, 3).unwrap();

    // Act
    let forward = decoded(&render_with_manifest(&fixture.package, &forward, VARIANTS).unwrap());
    let reversed = decoded(&render_with_manifest(&fixture.package, &reversed, VARIANTS).unwrap());

    // Assert
    assert_eq!(forward.dimensions(), (320, 240));
    assert_eq!(forward.get_pixel(11, 20), &Rgba([0, 0, 255, 255]));
    assert_eq!(reversed.get_pixel(10, 20), &Rgba([0, 2, 2, 255]));
    assert_eq!(reversed.get_pixel(11, 20), &Rgba([0, 3, 2, 255]));
}

#[test]
fn player_compositor_uses_base_clothes_when_cloth_zero_and_omits_weapon_zero() {
    // Arrange
    let fixture = Fixture::new();
    let key = PlayerFrameKey::new("warrior-male", None, 1, 1, 0, 0).unwrap();

    // Act
    let output = decoded(&render_with_manifest(&fixture.package, &key, VARIANTS).unwrap());

    // Assert
    assert_eq!(output.get_pixel(10, 20), &Rgba([102, 2, 0, 255]));
    assert_eq!(output.get_pixel(11, 20), &Rgba([103, 2, 0, 255]));
    assert_eq!(output.get_pixel(12, 20), &Rgba([0, 0, 0, 0]));
}

#[test]
fn player_compositor_falls_back_to_stand_and_preserves_shadow_action() {
    // Arrange
    let fixture = Fixture::new();
    let unknown = PlayerFrameKey::new("warrior-male", Some("受伤"), 0, 0, 2, 0).unwrap();
    let emote = PlayerFrameKey::new("warrior-male", Some("打坐"), 0, 0, 2, 0).unwrap();

    // Act
    let fallback = decoded(&render_with_manifest(&fixture.package, &unknown, VARIANTS).unwrap());
    let shadow = decoded(&render_with_manifest(&fixture.package, &emote, VARIANTS).unwrap());

    // Assert
    assert_eq!(fallback.get_pixel(10, 20), &Rgba([0, 0, 0, 255]));
    assert_eq!(shadow.get_pixel(10, 20), &Rgba([20, 20, 20, 255]));
}

#[test]
fn player_compositor_rejects_a_frame_outside_the_declared_action() {
    // Arrange
    let fixture = Fixture::new();
    let key = PlayerFrameKey::new("warrior-male", None, 8, 0, 1, 0).unwrap();

    // Act
    let result = render_with_manifest(&fixture.package, &key, VARIANTS);

    // Assert
    assert!(matches!(result, Err(PlayerFrameError::NoFrame)));
}

#[test]
fn sitting_reused_atlas_uses_action_index_for_geometry_but_direction_for_crop() {
    // Arrange
    let fixture = Fixture::new();
    fixture.add_sit_reuse_sheet();
    let key = PlayerFrameKey::new("warrior-female", Some("打坐"), 1, 0, 7, 0).unwrap();

    // Act
    let image = decoded(&render_with_manifest(&fixture.package, &key, SIT_REUSE_VARIANTS).unwrap());

    // Assert
    assert_eq!(image.get_pixel(25, 30), &Rgba([2, 0, 0, 255]));
    assert_eq!(image.get_pixel(40, 50), &Rgba([0, 0, 0, 0]));
}

#[test]
fn jump_action_omits_baked_shadow_so_shadow_stays_grounded() {
    let key = PlayerFrameKey::new("warrior-male", Some("跳跃"), 0, 0, 1, 0).unwrap();
    let layers = super::render::plan_with_manifest(&key, VARIANTS).unwrap();
    assert!(
        layers.iter().all(|layer| !layer.sheet.contains("shadow")),
        "jumping composite must omit shadow layer"
    );
}
