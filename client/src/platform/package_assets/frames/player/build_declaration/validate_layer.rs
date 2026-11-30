use std::fs::File;
use std::io::Read;
use std::path::{Component, Path};

use serde_json::Value;

use super::model::Layer;
use super::validate_value::{array, number, object, required};

pub(super) fn layer(
    value: &Value,
    assets_root: &Path,
    variant: &str,
    frame_count: u32,
    frames_per_direction: u32,
) -> Result<Layer, String> {
    let context = format!("{variant} player layer");
    let object = object(value, &context)?;
    let required_keys = [
        "canvas_height",
        "canvas_width",
        "cell_height",
        "cell_width",
        "center_x",
        "center_y",
        "frames",
        "frames_per_direction",
        "ignored_tail_frames",
        "sheet",
        "sheet_height",
        "sheet_sha256",
        "sheet_width",
        "source",
        "source_bytes",
        "source_frame_count",
        "source_sha256",
    ];
    let mut allowed_keys = required_keys.to_vec();
    allowed_keys.push("source_archive_sha256");
    super::validate_value::allowed_keys(object, &allowed_keys, &context)?;
    for key in required_keys {
        required(object, key, &context)?;
    }
    if number(&object["canvas_width"], &context)? != 320
        || number(&object["canvas_height"], &context)? != 240
    {
        return Err(format!(
            "{context}: incompatible canvas or direction layout"
        ));
    }
    let sheet = object["sheet"]
        .as_str()
        .ok_or_else(|| format!("{context}: sheet is not a string"))?;
    let sheet = safe_player_sheet(sheet, variant)?;
    let layer_fpd = number(&object["frames_per_direction"], &context)?;
    // Three source sit-clothes-007 sheets retain the full 10-frame atlas even
    // though the declared sitting action selects one frame per direction.
    // The server indexes their geometry with the action index (d*1+f), but
    // crops from the sheet using its own 10-column cell dimensions.
    let authentic_sit_reuse = matches!(variant, "warrior-female" | "taoist-male" | "taoist-female")
        && sheet == format!("player/{variant}/sit-clothes-007.png")
        && frames_per_direction == 1
        && layer_fpd == 10;
    if layer_fpd != frames_per_direction && !authentic_sit_reuse {
        return Err(format!("{context}: incompatible layer direction layout"));
    }
    let layer_frame_count = layer_fpd
        .checked_mul(8)
        .ok_or_else(|| format!("{context}: layer frame count overflow"))?;
    if layer_frame_count < frame_count {
        return Err(format!("{context}: layer has fewer frames than action"));
    }
    let cell_width = number(&object["cell_width"], &context)?;
    let cell_height = number(&object["cell_height"], &context)?;
    if cell_width == 0 || cell_height == 0 || cell_width > 320 || cell_height > 240 {
        return Err(format!("{context}: invalid cell dimensions"));
    }
    let sheet_width = number(&object["sheet_width"], &context)?;
    let sheet_height = number(&object["sheet_height"], &context)?;
    if sheet_width != cell_width * layer_fpd || sheet_height != cell_height * 8 {
        return Err(format!("{context}: sheet grid dimensions disagree"));
    }
    let ignored_tail = number(&object["ignored_tail_frames"], &context)?;
    let source_frame_count = number(&object["source_frame_count"], &context)?;
    if layer_frame_count.checked_add(ignored_tail) != Some(source_frame_count) {
        return Err(format!("{context}: source frame count disagrees"));
    }
    for key in ["center_x", "center_y"] {
        object[key]
            .as_i64()
            .ok_or_else(|| format!("{context}: {key} is not an integer"))?;
    }
    for key in ["source", "sheet_sha256", "source_sha256"] {
        let text = object[key]
            .as_str()
            .ok_or_else(|| format!("{context}: {key} is not a string"))?;
        if text.is_empty() {
            return Err(format!("{context}: {key} is empty"));
        }
        if key.ends_with("sha256") && !is_sha256(text) {
            return Err(format!("{context}: {key} is not a SHA-256 digest"));
        }
    }
    if let Some(value) = object.get("source_archive_sha256") {
        let digest = value
            .as_str()
            .ok_or_else(|| format!("{context}: source_archive_sha256 is not a string"))?;
        if !is_sha256(digest) {
            return Err(format!(
                "{context}: source_archive_sha256 is not a SHA-256 digest"
            ));
        }
    }
    if number(&object["source_bytes"], &context)? == 0 {
        return Err(format!("{context}: empty source image"));
    }
    check_png_header(assets_root, &sheet, sheet_width, sheet_height)?;

    let source_frames = array(&object["frames"], &context)?;
    if source_frames.len() != layer_frame_count as usize {
        return Err(format!("{context}: frame geometry count disagrees"));
    }
    let mut frames = Vec::with_capacity(source_frames.len());
    for (index, entry) in source_frames.iter().enumerate() {
        let tuple = array(entry, &context)?;
        if tuple.len() != 4 {
            return Err(format!(
                "{context}: frame {index} does not have four values"
            ));
        }
        let mut frame = [0_i64; 4];
        for (slot, value) in frame.iter_mut().zip(tuple) {
            *slot = value
                .as_i64()
                .ok_or_else(|| format!("{context}: frame {index} has a non-integer"))?;
        }
        if frame[0] <= 0
            || frame[1] <= 0
            || frame[0] > i64::from(cell_width)
            || frame[1] > i64::from(cell_height)
        {
            return Err(format!("{context}: frame {index} escapes its grid cell"));
        }
        frames.push(frame);
    }
    Ok(Layer {
        sheet,
        cell_width,
        cell_height,
        frames,
    })
}

pub(super) fn is_sha256(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn safe_player_sheet(raw: &str, variant: &str) -> Result<String, String> {
    let prefix = format!("/static/player/{variant}/");
    let name = raw
        .strip_prefix(&prefix)
        .ok_or_else(|| format!("{variant}: player sheet must be in its variant directory"))?;
    if name.is_empty()
        || !name.ends_with(".png")
        || name.contains('/')
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return Err(format!("{variant}: unsafe player sheet name"));
    }
    Ok(format!("player/{variant}/{name}"))
}

pub(super) fn check_png_header(root: &Path, sheet: &str, width: u32, height: u32) -> Result<(), String> {
    let mut path = root.to_path_buf();
    for part in Path::new(sheet).components() {
        let Component::Normal(name) = part else {
            return Err(format!("{sheet}: unsafe path component"));
        };
        path.push(name);
        if std::fs::symlink_metadata(&path)
            .map_err(|error| format!("{sheet}: {error}"))?
            .file_type()
            .is_symlink()
        {
            return Err(format!("{sheet}: symlinked sheet is unsupported"));
        }
    }
    let mut file = File::open(&path).map_err(|error| format!("{sheet}: {error}"))?;
    let mut header = [0_u8; 29];
    file.read_exact(&mut header)
        .map_err(|error| format!("{sheet}: read PNG header: {error}"))?;
    if header[..8] != *b"\x89PNG\r\n\x1a\n" || header[12..16] != *b"IHDR" {
        return Err(format!("{sheet}: invalid PNG signature or IHDR"));
    }
    let actual_width = u32::from_be_bytes(header[16..20].try_into().expect("four bytes"));
    let actual_height = u32::from_be_bytes(header[20..24].try_into().expect("four bytes"));
    if (actual_width, actual_height) != (width, height) {
        return Err(format!("{sheet}: PNG dimensions disagree with manifest"));
    }
    // Packaged sheets are palette-quantized since 2026-11-15. The runtime
    // cropper (`player/crop.rs`) decodes with `Transformations::ALPHA |
    // STRIP_16`, which expands every legal colour type to RGBA8, so accept
    // any legal depth/colour pair; interlacing is still rejected.
    let legal_depth = matches!(
        (header[24], header[25]),
        (1 | 2 | 4 | 8 | 16, 0) | (8 | 16, 2) | (1 | 2 | 4 | 8, 3) | (8 | 16, 4 | 6)
    );
    if !legal_depth || header[26..29] != [0, 0, 0] {
        return Err(format!("{sheet}: expected a non-interlaced PNG"));
    }
    Ok(())
}
