//! Build-only conversion of the source v1 player manifest to typed Rust.
//! Include this file from client/build.rs; never include it in production code.

#[path = "build_declaration/emit.rs"]
mod emit;
#[path = "build_declaration/model.rs"]
mod model;
#[path = "build_declaration/validate.rs"]
mod validate;
#[path = "build_declaration/validate_effect.rs"]
mod validate_effect;
#[path = "build_declaration/validate_contract.rs"]
mod validate_contract;
#[path = "build_declaration/validate_layer.rs"]
mod validate_layer;
#[path = "build_declaration/validate_value.rs"]
mod validate_value;

use std::collections::BTreeSet;
use std::path::Path;

use model::Manifest;

fn referenced_sheets(manifest: &Manifest) -> BTreeSet<String> {
    let mut sheets = BTreeSet::new();
    for variant in &manifest.variants {
        for action in &variant.actions {
            for (_, layer) in &action.base_layers {
                sheets.insert(layer.sheet.clone());
            }
            for (_, layer) in action
                .clothes
                .iter()
                .chain(&action.weapons)
                .chain(&action.weapon_effects)
            {
                sheets.insert(layer.sheet.clone());
            }
        }
    }
    for (_, effect) in &manifest.cloth_effects {
        sheets.insert(effect.sheet.clone());
    }
    sheets
}

fn compile_manifest_with_paths(
    source: &[u8],
    assets_root: &Path,
) -> Result<(String, BTreeSet<String>), String> {
    let declaration: serde_json::Value = serde_json::from_slice(source)
        .map_err(|error| format!("invalid player manifest JSON: {error}"))?;
    let manifest = validate::manifest(&declaration, assets_root)?;
    let sheets = referenced_sheets(&manifest);
    Ok((emit::rust_source(&manifest), sheets))
}

#[cfg(test)]
pub fn compile_manifest(source: &[u8], assets_root: &Path) -> Result<String, String> {
    compile_manifest_with_paths(source, assets_root).map(|(rust, _)| rust)
}

// Build-script only: the client binary compiles this file just for its tests.
#[cfg(not(test))]
pub fn write_typed_manifest(
    manifest_path: &Path,
    assets_root: &Path,
    output: &Path,
) -> Result<BTreeSet<String>, String> {
    let source = std::fs::read(manifest_path)
        .map_err(|error| format!("read player manifest {}: {error}", manifest_path.display()))?;
    let (rust, sheets) = compile_manifest_with_paths(&source, assets_root)?;
    std::fs::write(output, rust)
        .map_err(|error| format!("write typed player manifest {}: {error}", output.display()))?;
    Ok(sheets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, ImageFormat, RgbaImage};
    use serde_json::json;
    use std::io::Cursor;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

    struct Fixture {
        root: std::path::PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let serial = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "xlqy-player-manifest-{}-{serial}",
                std::process::id()
            ));
            let dir = root.join("player/warrior-male");
            std::fs::create_dir_all(&dir).unwrap();
            let mut bytes = Cursor::new(Vec::new());
            DynamicImage::ImageRgba8(RgbaImage::new(2, 16))
                .write_to(&mut bytes, ImageFormat::Png)
                .unwrap();
            std::fs::write(dir.join("test.png"), bytes.into_inner()).unwrap();
            Self { root }
        }

        fn layer(&self) -> serde_json::Value {
            let frames = vec![[2, 2, 1, 1]; 8];
            json!({
                "canvas_width":320,"canvas_height":240,"cell_width":2,"cell_height":2,
                "center_x":1,"center_y":1,"frames":frames,
                "frames_per_direction":1,"ignored_tail_frames":0,
                "sheet":"/static/player/warrior-male/test.png","sheet_width":2,"sheet_height":16,
                "sheet_sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "source":"source.Img","source_bytes":42,"source_frame_count":8,
                "source_sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
            })
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.root).unwrap();
        }
    }

    #[test]
    fn build_declaration_rejects_unsupported_manifest_version() {
        // Arrange
        let source = br#"{"schema_version":2,"source_contract":{},"variants":{}}"#;

        // Act
        let result = compile_manifest(source, std::path::Path::new("."));

        // Assert
        assert!(result
            .unwrap_err()
            .contains("unsupported player manifest schema version"));
    }

    #[test]
    fn build_declaration_validates_player_layer_sheet_and_frame_geometry() {
        // Arrange
        let fixture = Fixture::new();
        let layer = fixture.layer();

        // Act
        let parsed = validate_layer::layer(&layer, &fixture.root, "warrior-male", 8, 1).unwrap();

        // Assert
        assert_eq!(parsed.sheet, "player/warrior-male/test.png");
        assert_eq!(parsed.frames.len(), 8);
        assert_eq!(parsed.frames[0], [2, 2, 1, 1]);
    }

    #[test]
    fn build_declaration_rejects_cross_variant_player_sheet() {
        // Arrange
        let fixture = Fixture::new();
        let mut layer = fixture.layer();
        layer["sheet"] = json!("/static/player/mage-male/test.png");

        // Act
        let result = validate_layer::layer(&layer, &fixture.root, "warrior-male", 8, 1);

        // Assert
        assert!(result.unwrap_err().contains("variant directory"));
    }

    #[test]
    fn real_manifest_retains_source_sitting_equipment_atlas_reuse() {
        // Arrange
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
        let source = std::fs::read(assets.join("player/manifest.json")).unwrap();
        let root: serde_json::Value = serde_json::from_slice(&source).unwrap();
        let variants = ["warrior-female", "taoist-male", "taoist-female"];

        // Act
        let layers = variants.map(|variant| {
            let value =
                &root["variants"][variant]["actions"]["打坐"]["equipment_layers"]["clothes"]["7"];
            validate_layer::layer(value, &assets, variant, 8, 1).unwrap()
        });

        // Assert
        for (variant, layer) in variants.into_iter().zip(layers) {
            assert_eq!(layer.frames.len(), 80);
            assert_eq!(layer.sheet, format!("player/{variant}/sit-clothes-007.png"));
        }
    }

    #[test]
    fn real_manifest_declares_source_jump_for_every_variant() {
        // Arrange
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
        let source = std::fs::read(assets.join("player/manifest.json")).unwrap();
        let root: serde_json::Value = serde_json::from_slice(&source).unwrap();

        // Act
        let manifest = validate::manifest(&root, &assets).unwrap();

        // Assert
        assert_eq!(manifest.variants.len(), 6);
        for variant in &manifest.variants {
            let jump = variant.actions.iter().find(|a| a.name == "跳跃").unwrap();
            assert_eq!(jump.frames_per_direction, 10, "{}", variant.name);
            assert_eq!((jump.clothes.len(), jump.weapons.len()), (11, 11));
            let base = format!("player/{}/jump-clothes.png", variant.name);
            assert!(jump.base_layers.iter().any(|(_, layer)| layer.sheet == base));
        }
    }

    #[test]
    fn rerun_sheets_match_validated_base_and_equipment_layers() {
        // Arrange
        let make_layer = |sheet: &str| model::Layer {
            sheet: sheet.to_owned(),
            cell_width: 2,
            cell_height: 2,
            frames: vec![[2, 2, 1, 1]],
        };
        let manifest = model::Manifest {
            variants: vec![model::Variant {
                name: "warrior-male".to_owned(),
                actions: vec![model::Action {
                    name: "站立".to_owned(),
                    frames_per_direction: 1,
                    layer_orders: vec![],
                    base_layers: vec![(model::LayerKind::Clothes, make_layer("player/base.png"))],
                    clothes: vec![(1, make_layer("player/equipment.png"))],
                    weapons: vec![(2, make_layer("player/base.png"))],
                    weapon_effects: vec![(4, make_layer("player/effect.png"))],
                }],
            }],
            cloth_effects: vec![],
        };

        // Act
        let sheets = referenced_sheets(&manifest);

        // Assert
        assert_eq!(
            sheets.into_iter().collect::<Vec<_>>(),
            vec!["player/base.png", "player/effect.png", "player/equipment.png"]
        );
    }
}
