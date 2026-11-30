//! Offline source-v2 mount declaration compiler. Never included by runtime code.

#[path = "build_declaration/emit.rs"]
mod emit;
#[path = "build_declaration/model.rs"]
mod model;
#[path = "build_declaration/validate.rs"]
mod validate;
#[path = "build_declaration/validate_glow.rs"]
mod validate_glow;
#[path = "build_declaration/validate_layer.rs"]
mod validate_layer;

use std::collections::BTreeSet;
use std::path::Path;

use model::Manifest;

fn referenced_sheets(manifest: &Manifest) -> BTreeSet<String> {
    let mut sheets = BTreeSet::new();
    for visual in &manifest.mounts {
        sheets.insert(relative_sheet(&visual.stand.sheet));
        sheets.insert(relative_sheet(&visual.run.sheet));
    }
    for visual in &manifest.riders {
        for action in [&visual.stand, &visual.run] {
            sheets.insert(relative_sheet(&action.clothes.sheet));
            sheets.insert(relative_sheet(&action.weapon.sheet));
            for layer in action
                .equipment_clothes
                .values()
                .chain(action.equipment_weapons.values())
            {
                sheets.insert(relative_sheet(&layer.sheet));
            }
            for glow in action.weapon_effects.values() {
                sheets.insert(relative_sheet(&glow.sheet));
            }
        }
    }
    sheets
}

fn relative_sheet(sheet: &str) -> String {
    sheet
        .strip_prefix("/static/")
        .expect("validated mount layer uses the static package namespace")
        .to_owned()
}

fn compile_manifest_with_paths(
    source: &[u8],
    assets_root: &Path,
) -> Result<(String, BTreeSet<String>), String> {
    let declaration: serde_json::Value = serde_json::from_slice(source)
        .map_err(|error| format!("invalid mount manifest JSON: {error}"))?;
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
        .map_err(|error| format!("read mount manifest {}: {error}", manifest_path.display()))?;
    let (rust, sheets) = compile_manifest_with_paths(&source, assets_root)?;
    std::fs::write(output, rust)
        .map_err(|error| format!("write typed mount manifest {}: {error}", output.display()))?;
    Ok(sheets)
}

#[cfg(test)]
#[path = "build_declaration/tests.rs"]
mod tests;
