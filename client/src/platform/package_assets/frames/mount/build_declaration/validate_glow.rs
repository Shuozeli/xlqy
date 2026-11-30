//! Rider 武器特效 for 骑站/骑行 (KmNpc.cpp:2052-2064): packed cells shared
//! with the player paper-doll exporter, keyed by weapon item class 1..=4.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Component, Path};

use serde_json::Value;

use super::model::GlowLayer;
use super::validate_layer::{exact_keys, object, required, text, u32_field};

pub(super) fn weapon_effects(
    value: &Value,
    root: &Path,
    context: &str,
) -> Result<BTreeMap<u32, GlowLayer>, String> {
    let entries = object(value, context)?;
    let mut parsed = BTreeMap::new();
    for (id, value) in entries {
        let class = id
            .parse::<u32>()
            .ok()
            .filter(|class| (1..=4).contains(class) && id == &class.to_string())
            .ok_or_else(|| format!("{context}: invalid weapon effect class {id:?}"))?;
        parsed.insert(class, glow(value, root, &format!("{context}/glow {id}"))?);
    }
    Ok(parsed)
}

fn glow(value: &Value, root: &Path, context: &str) -> Result<GlowLayer, String> {
    let source = object(value, context)?;
    exact_keys(
        source,
        &[
            "sheet",
            "sheet_sha256",
            "frames_per_direction",
            "sheet_width",
            "sheet_height",
            "cell_width",
            "cell_height",
            "canvas_width",
            "canvas_height",
            "center_x",
            "center_y",
            "source",
            "source_bytes",
            "source_sha256",
            "source_frame_count",
            "ignored_tail_frames",
            "frames",
        ],
        context,
    )?;
    let field = |key: &str| u32_field(source, key, context);
    let (cell_width, cell_height) = (field("cell_width")?, field("cell_height")?);
    if field("frames_per_direction")? != 10
        || field("source_frame_count")? != 80
        || field("ignored_tail_frames")? != 0
        || field("canvas_width")? != 320
        || field("canvas_height")? != 240
        || cell_width == 0
        || cell_height == 0
        || cell_width > 320
        || cell_height > 240
        || field("sheet_width")? != cell_width * 10
        || field("sheet_height")? != cell_height * 8
        || field("source_bytes")? == 0
    {
        return Err(format!("{context}: glow grid contract changed"));
    }
    for key in ["sheet_sha256", "source_sha256"] {
        let digest = text(source, key, context)?;
        if digest.len() != 64
            || !digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(format!("{context}: {key} is not a SHA-256 digest"));
        }
    }
    let signed = |key: &str| {
        required(source, key, context)?
            .as_i64()
            .filter(|value| value.unsigned_abs() <= 320)
            .ok_or_else(|| format!("{context}: {key} is not a bounded integer"))
    };
    let frames = required(source, "frames", context)?
        .as_array()
        .filter(|frames| frames.len() == 80)
        .ok_or_else(|| format!("{context}: expected 80 glow frames"))?
        .iter()
        .map(|frame| frame_geometry(frame, cell_width, cell_height, context))
        .collect::<Result<Vec<_>, _>>()?;
    let sheet = text(source, "sheet", context)?;
    check_png(root, sheet, cell_width * 10, cell_height * 8, context)?;
    Ok(GlowLayer {
        sheet: sheet.to_owned(),
        cell_width,
        cell_height,
        center_x: signed("center_x")?,
        center_y: signed("center_y")?,
        frames,
    })
}

fn frame_geometry(
    value: &Value,
    cell_width: u32,
    cell_height: u32,
    context: &str,
) -> Result<[i64; 4], String> {
    let values = value
        .as_array()
        .filter(|values| values.len() == 4)
        .ok_or_else(|| format!("{context}: glow frame is not four integers"))?;
    let mut frame = [0_i64; 4];
    for (slot, value) in frame.iter_mut().zip(values) {
        *slot = value
            .as_i64()
            .ok_or_else(|| format!("{context}: glow frame is not four integers"))?;
    }
    if frame[0] <= 0
        || frame[1] <= 0
        || frame[0] > i64::from(cell_width)
        || frame[1] > i64::from(cell_height)
        || frame[2] < 0
        || frame[3] < 0
        || frame[2] + frame[0] > 320
        || frame[3] + frame[1] > 240
    {
        return Err(format!("{context}: glow frame escapes its cell or canvas"));
    }
    Ok(frame)
}

fn check_png(
    root: &Path,
    sheet: &str,
    width: u32,
    height: u32,
    context: &str,
) -> Result<(), String> {
    let relative = sheet
        .strip_prefix("/static/player/")
        .filter(|name| name.ends_with(".png") && !name.contains("..") && !name.contains('\\'))
        .ok_or_else(|| format!("{context}: glow sheet is outside the player package"))?;
    let mut path = root.join("player");
    for part in Path::new(relative).components() {
        let Component::Normal(name) = part else {
            return Err(format!("{context}: unsafe glow sheet path"));
        };
        path.push(name);
        let metadata =
            std::fs::symlink_metadata(&path).map_err(|error| format!("{context}: {error}"))?;
        if metadata.file_type().is_symlink() {
            return Err(format!("{context}: glow sheet follows a symlink"));
        }
    }
    let mut header = [0_u8; 24];
    std::fs::File::open(&path)
        .and_then(|mut file| file.read_exact(&mut header))
        .map_err(|error| format!("{context}: glow PNG header unreadable: {error}"))?;
    if &header[..8] != b"\x89PNG\r\n\x1a\n" || &header[12..16] != b"IHDR" {
        return Err(format!("{context}: glow sheet is not a PNG"));
    }
    let actual = (
        u32::from_be_bytes(header[16..20].try_into().expect("four bytes")),
        u32::from_be_bytes(header[20..24].try_into().expect("four bytes")),
    );
    if actual != (width, height) {
        return Err(format!(
            "{context}: glow PNG dimensions disagree with the declaration"
        ));
    }
    Ok(())
}
