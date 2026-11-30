use std::fmt::Write as _;

use super::model::{Layer, Manifest, RiderAction};

pub(super) fn rust_source(manifest: &Manifest) -> String {
    let mut output = String::from("// Generated from data/items/mounts.json; do not edit.\n");
    output.push_str("const MOUNT_VISUALS: &[MountVisual] = &[\n");
    for visual in &manifest.mounts {
        write!(output, "MountVisual {{ key: {:?}, stand: ", visual.key).unwrap();
        layer(&mut output, &visual.stand);
        output.push_str(", run: ");
        layer(&mut output, &visual.run);
        output.push_str(" },\n");
    }
    output.push_str("];\nconst RIDER_VISUALS: &[RiderVisual] = &[\n");
    for visual in &manifest.riders {
        write!(output, "RiderVisual {{ key: {:?}, stand: ", visual.key).unwrap();
        action(&mut output, &visual.stand);
        output.push_str(", run: ");
        action(&mut output, &visual.run);
        output.push_str(" },\n");
    }
    output.push_str("];\n");
    output
}

fn layer(output: &mut String, layer: &Layer) {
    write!(
        output,
        "Layer {{ sheet: {:?}, frame_width: {}, frame_height: {}, center_x: {}, center_y: {} }}",
        layer.sheet, layer.frame_width, layer.frame_height, layer.center_x, layer.center_y
    )
    .unwrap();
}

fn action(output: &mut String, action: &RiderAction) {
    output.push_str("RiderAction { clothes: ");
    layer(output, &action.clothes);
    output.push_str(", weapon: ");
    layer(output, &action.weapon);
    for (field, entries) in [
        ("equipment_clothes", &action.equipment_clothes),
        ("equipment_weapons", &action.equipment_weapons),
    ] {
        write!(output, ", {field}: &[").unwrap();
        for (id, layer_value) in entries {
            write!(output, "EquipmentLayer {{ id: {id}, layer: ").unwrap();
            layer(output, layer_value);
            output.push_str(" },");
        }
        output.push(']');
    }
    output.push_str(", weapon_effects: &[");
    for (class, glow) in &action.weapon_effects {
        write!(
            output,
            "GlowLayer {{ class: {class}, sheet: {:?}, cell_width: {}, cell_height: {}, center_x: {}, center_y: {}, frames: &{:?} }},",
            glow.sheet, glow.cell_width, glow.cell_height, glow.center_x, glow.center_y, glow.frames
        )
        .unwrap();
    }
    output.push_str("], orders: &[");
    for order in &action.orders {
        write!(output, "{order:?},").unwrap();
    }
    output.push_str("] }");
}
