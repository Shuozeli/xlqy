use std::fmt::Write as _;

use super::model::{Layer, Manifest};

/// Emit only validated values. The native executable never loads the JSON.
pub(super) fn rust_source(manifest: &Manifest) -> String {
    let mut rust = String::from("// Generated from assets/player/manifest.json; do not edit.\n");
    rust.push_str("const PLAYER_VARIANTS: &[Variant] = &[\n");
    for variant in &manifest.variants {
        writeln!(rust, "Variant {{ name: {:?}, actions: &[", variant.name).unwrap();
        for action in &variant.actions {
            writeln!(
                rust,
                "Action {{ name: {:?}, frames_per_direction: {}, layer_orders: &[",
                action.name, action.frames_per_direction
            )
            .unwrap();
            for order in &action.layer_orders {
                rust.push_str("&[");
                for kind in order {
                    write!(rust, "{},", kind.source()).unwrap();
                }
                rust.push_str("],\n");
            }
            rust.push_str("], base_layers: &[\n");
            for (kind, layer) in &action.base_layers {
                write!(rust, "BaseLayer {{ kind: {}, layer: ", kind.source()).unwrap();
                emit_layer(&mut rust, layer);
                rust.push_str(" },\n");
            }
            rust.push_str("], clothes: &[\n");
            for (id, layer) in &action.clothes {
                write!(rust, "EquipmentLayer {{ id: {id}, layer: ").unwrap();
                emit_layer(&mut rust, layer);
                rust.push_str(" },\n");
            }
            for (field, layers) in [
                ("weapons", &action.weapons),
                ("weapon_effects", &action.weapon_effects),
            ] {
                write!(rust, "], {field}: &[\n").unwrap();
                for (id, layer) in layers {
                    write!(rust, "EquipmentLayer {{ id: {id}, layer: ").unwrap();
                    emit_layer(&mut rust, layer);
                    rust.push_str(" },\n");
                }
            }
            rust.push_str("] },\n");
        }
        rust.push_str("] },\n");
    }
    rust.push_str("];\nconst CLOTH_EFFECTS: &[ClothEffect] = &[\n");
    for (class, effect) in &manifest.cloth_effects {
        writeln!(
            rust,
            "ClothEffect {{ class: {class}, sheet: {:?}, frame_width: {}, frame_height: {}, frame_count: {}, center_x: {}, center_y: {} }},",
            effect.sheet,
            effect.frame_width,
            effect.frame_height,
            effect.frame_count,
            effect.center_x,
            effect.center_y
        )
        .unwrap();
    }
    rust.push_str("];\n");
    rust
}

fn emit_layer(rust: &mut String, layer: &Layer) {
    write!(
        rust,
        "Layer {{ sheet: {:?}, cell_width: {}, cell_height: {}, frames: &[",
        layer.sheet, layer.cell_width, layer.cell_height
    )
    .unwrap();
    for frame in &layer.frames {
        write!(rust, "{:?},", frame).unwrap();
    }
    rust.push_str("] }");
}
