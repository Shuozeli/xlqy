use std::{fmt::Write, fs, path::PathBuf};

#[path = "../../../build_support/flatc.rs"]
mod flatc;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../../build_support/flatc.rs");
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    flatc::generate_wrapper(&manifest);
    generate_player_overlay_registry(&manifest);
}

fn generate_player_overlay_registry(manifest_dir: &std::path::Path) {
    let asset_manifest = manifest_dir.join("../../../assets/player/manifest.json");
    let data_offsets = manifest_dir.join("../../../data/sprites/player_action_offsets.json");
    println!("cargo:rerun-if-changed={}", asset_manifest.display());
    println!("cargo:rerun-if-changed={}", data_offsets.display());

    let mut generated = String::from(
        "pub fn player_action_first_offsets(variant: &str, cloth: u16, action: &str) -> Option<&'static [f32]> {\n    match (variant, cloth, action) {\n",
    );

    if asset_manifest.is_file() {
        let root: serde_json::Value = serde_json::from_slice(
            &fs::read(&asset_manifest).expect("read extracted player manifest"),
        )
        .expect("parse extracted player manifest");
        for (variant, variant_value) in root["variants"]
            .as_object()
            .expect("player manifest variants")
        {
            for (action_name, action) in variant_value["actions"]
                .as_object()
                .expect("player action map")
            {
                let equipment = action["equipment_layers"]["clothes"].as_object();
                for cloth in 1_u16..=11 {
                    let cloth_key = cloth.to_string();
                    let layer = equipment
                        .and_then(|layers| layers.get(&cloth_key))
                        .filter(|layer| layer.is_object())
                        .unwrap_or(&action["layers"]["clothes"]);
                    let frames_per_direction = layer["frames_per_direction"]
                        .as_u64()
                        .or_else(|| action["frames_per_direction"].as_u64())
                        .expect("frames per direction")
                        as usize;
                    let frames = layer["frames"].as_array().expect("player layer frames");
                    let offsets = (0..8)
                        .map(|direction| {
                            frames[direction * frames_per_direction][3]
                                .as_i64()
                                .expect("source OffsetY")
                        })
                        .collect::<Vec<_>>();
                    write_arm(&mut generated, variant, cloth, action_name, &offsets);
                }
            }
        }
    } else {
        let root: serde_json::Value = serde_json::from_slice(
            &fs::read(&data_offsets).expect("read data/sprites/player_action_offsets.json"),
        )
        .expect("parse data/sprites/player_action_offsets.json");
        assert_eq!(
            root["format"].as_str(),
            Some("xlqy-player-action-offsets"),
            "unexpected player_action_offsets.json format"
        );
        assert_eq!(
            root["version"].as_u64(),
            Some(1),
            "unsupported player_action_offsets.json version"
        );
        for entry in root["entries"]
            .as_array()
            .expect("player_action_offsets entries")
        {
            let variant = entry["variant"].as_str().expect("entry variant");
            let cloth = entry["cloth"].as_u64().expect("entry cloth") as u16;
            let action_name = entry["action"].as_str().expect("entry action");
            let offsets = entry["offsets"]
                .as_array()
                .expect("entry offsets")
                .iter()
                .map(|v| v.as_i64().expect("offset i64"))
                .collect::<Vec<_>>();
            assert_eq!(offsets.len(), 8, "expected 8 directional offsets");
            write_arm(&mut generated, variant, cloth, action_name, &offsets);
        }
    }

    generated.push_str("        _ => None,\n    }\n}\n");
    let output =
        PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("player_overlay_registry.rs");
    fs::write(output, generated).expect("write player overlay registry");
}

fn write_arm(out: &mut String, variant: &str, cloth: u16, action: &str, offsets: &[i64]) {
    writeln!(
        out,
        "        ({variant:?}, {cloth}, {action:?}) => Some(&[{}.0]),",
        offsets
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(".0, ")
    )
    .unwrap();
}
