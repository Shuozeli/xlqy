//! Equipment effect declarations (`KmNpc::UpdateEquip`, blade2/src/KmNpc.cpp
//! 2013-2064): weapon glows and clothes auras exist only for item classes
//! 1 法, 2 宝, 3 仙 and 4 神.

use std::path::Path;

use serde_json::Value;

use super::model::{ClothEffect, Layer};
use super::validate_layer::{check_png_header, is_sha256};
use super::validate_value::{exact_keys, number, object, required};

const CLASSES: std::ops::RangeInclusive<u32> = 1..=4;
const AURA_FRAMES: u32 = 15;

pub(super) fn weapon_effect_classes(layers: &[(u32, Layer)], context: &str) -> Result<(), String> {
    match layers.iter().find(|(class, _)| !CLASSES.contains(class)) {
        Some((class, _)) => Err(format!(
            "{context}: weapon effect class {class} is not 1..=4"
        )),
        None => Ok(()),
    }
}

pub(super) fn cloth_effects(
    value: &Value,
    assets_root: &Path,
) -> Result<Vec<(u32, ClothEffect)>, String> {
    let entries = object(value, "cloth_effects")?;
    let mut parsed = Vec::with_capacity(entries.len());
    for (id, value) in entries {
        let class = id
            .parse::<u32>()
            .ok()
            .filter(|class| CLASSES.contains(class) && id == &class.to_string())
            .ok_or_else(|| format!("cloth_effects: invalid clothes class {id:?}"))?;
        parsed.push((class, cloth_effect(value, assets_root, id)?));
    }
    parsed.sort_by_key(|(class, _)| *class);
    Ok(parsed)
}

fn cloth_effect(value: &Value, assets_root: &Path, id: &str) -> Result<ClothEffect, String> {
    let context = format!("cloth_effects.{id}");
    let entry = object(value, &context)?;
    exact_keys(
        entry,
        &[
            "center_x",
            "center_y",
            "directions",
            "frame_count",
            "frame_height",
            "frame_width",
            "frames_per_direction",
            "sheet",
            "sheet_height",
            "sheet_sha256",
            "sheet_width",
            "source",
            "source_bytes",
            "source_sha256",
        ],
        &context,
    )?;
    let field = |key: &str| number(required(entry, key, &context)?, &context);
    let (frame_width, frame_height) = (field("frame_width")?, field("frame_height")?);
    if field("directions")? != 1
        || field("frame_count")? != AURA_FRAMES
        || field("frames_per_direction")? != AURA_FRAMES
        || frame_width == 0
        || frame_height == 0
        || frame_width > 1024
        || frame_height > 1024
        || field("sheet_width")? != frame_width * AURA_FRAMES
        || field("sheet_height")? != frame_height
        || field("source_bytes")? == 0
    {
        return Err(format!("{context}: aura grid contract changed"));
    }
    for key in ["sheet_sha256", "source_sha256"] {
        if !entry[key].as_str().is_some_and(is_sha256) {
            return Err(format!("{context}: {key} is not a SHA-256 digest"));
        }
    }
    if entry["source"].as_str().is_none_or(str::is_empty) {
        return Err(format!("{context}: source is empty"));
    }
    let signed = |key: &str| {
        entry[key]
            .as_i64()
            .filter(|value| value.unsigned_abs() <= 1024)
            .ok_or_else(|| format!("{context}: {key} is not a bounded integer"))
    };
    let name = entry["sheet"]
        .as_str()
        .and_then(|sheet| sheet.strip_prefix("/static/player/effects/"))
        .filter(|name| {
            name.ends_with(".png")
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        })
        .ok_or_else(|| format!("{context}: aura sheet is outside player/effects"))?;
    let sheet = format!("player/effects/{name}");
    check_png_header(assets_root, &sheet, frame_width * AURA_FRAMES, frame_height)?;
    Ok(ClothEffect {
        sheet,
        frame_width,
        frame_height,
        frame_count: AURA_FRAMES,
        center_x: signed("center_x")?,
        center_y: signed("center_y")?,
    })
}
