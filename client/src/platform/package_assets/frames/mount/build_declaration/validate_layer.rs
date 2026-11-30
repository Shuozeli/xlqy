use std::io::Read;
use std::path::Path;

use serde_json::{Map, Value};

use super::model::Layer;

const LABEL_OFFSETS: &str = "first_frame_offset_y_by_direction";

pub(super) fn object<'a>(
    value: &'a Value,
    context: &str,
) -> Result<&'a Map<String, Value>, String> {
    value
        .as_object()
        .ok_or_else(|| format!("{context}: expected object"))
}

pub(super) fn required<'a>(
    object: &'a Map<String, Value>,
    key: &str,
    context: &str,
) -> Result<&'a Value, String> {
    object
        .get(key)
        .ok_or_else(|| format!("{context}: missing {key}"))
}

pub(super) fn exact_keys(
    object: &Map<String, Value>,
    expected: &[&str],
    context: &str,
) -> Result<(), String> {
    if object.len() != expected.len() || expected.iter().any(|key| !object.contains_key(*key)) {
        return Err(format!("{context}: source declaration keys changed"));
    }
    Ok(())
}

pub(super) fn u32_field(
    object: &Map<String, Value>,
    key: &str,
    context: &str,
) -> Result<u32, String> {
    required(object, key, context)?
        .as_u64()
        .and_then(|number| u32::try_from(number).ok())
        .ok_or_else(|| format!("{context}: {key} must be u32"))
}

pub(super) fn text<'a>(
    object: &'a Map<String, Value>,
    key: &str,
    context: &str,
) -> Result<&'a str, String> {
    required(object, key, context)?
        .as_str()
        .ok_or_else(|| format!("{context}: {key} must be a string"))
}

pub(super) fn layer(value: &Value, root: &Path, context: &str) -> Result<Layer, String> {
    let source = object(value, context)?;
    let mut keys = vec![
        "sheet",
        "frame_width",
        "frame_height",
        "frame_count",
        "directions",
        "frames_per_direction",
        "center_x",
        "center_y",
        "quad_offsets",
        "source",
        "source_sha256",
    ];
    // Rider clothes carry the source first-frame OffsetY used (server side)
    // to anchor the mounted name/帮派 labels; validate it, never ignore it.
    if let Some(offsets) = source.get(LABEL_OFFSETS) {
        let valid = offsets.as_array().is_some_and(|offsets| {
            offsets.len() == 8
                && offsets
                    .iter()
                    .all(|offset| offset.as_i64().is_some_and(|offset| offset.abs() <= 4096))
        });
        if !valid {
            return Err(format!("{context}: {LABEL_OFFSETS} must be 8 source offsets"));
        }
        keys.push(LABEL_OFFSETS);
    }
    exact_keys(source, &keys, context)?;
    let width = u32_field(source, "frame_width", context)?;
    let height = u32_field(source, "frame_height", context)?;
    if width == 0
        || height == 0
        || width > 4096
        || height > 4096
        || u32_field(source, "directions", context)? != 8
        || u32_field(source, "frames_per_direction", context)? != 10
        || u32_field(source, "frame_count", context)? != 80
    {
        return Err(format!("{context}: mount frame grid contract changed"));
    }
    let center_x = signed(source, "center_x", context)?;
    let center_y = signed(source, "center_y", context)?;
    if center_x.unsigned_abs() > 4096 || center_y.unsigned_abs() > 4096 {
        return Err(format!("{context}: mount hotspot is out of range"));
    }
    let sheet = text(source, "sheet", context)?;
    let relative = sheet
        .strip_prefix("/static/mounts/sheets/")
        .filter(|name| !name.is_empty() && name.ends_with(".png"))
        .ok_or_else(|| format!("{context}: mount sheet is outside package namespace"))?;
    if relative.contains('/')
        || relative.contains("..")
        || relative
            .chars()
            .any(|ch| ch.is_control() || matches!(ch, '\\' | '%' | '?' | '#' | ':'))
    {
        return Err(format!("{context}: unsafe mount sheet name"));
    }
    let root = root
        .canonicalize()
        .map_err(|error| format!("{context}: asset root unavailable: {error}"))?;
    let target = root.join("mounts/sheets").join(relative);
    let mut cursor = root.clone();
    for component in ["mounts", "sheets", relative] {
        cursor.push(component);
        let metadata = std::fs::symlink_metadata(&cursor)
            .map_err(|error| format!("{context}: source sheet missing: {error}"))?;
        if metadata.file_type().is_symlink() {
            return Err(format!("{context}: source sheet follows a symlink"));
        }
    }
    let canonical = target
        .canonicalize()
        .map_err(|error| format!("{context}: source sheet unreadable: {error}"))?;
    if !canonical.starts_with(&root) || !canonical.is_file() {
        return Err(format!("{context}: source sheet escapes package"));
    }
    let metadata = canonical
        .metadata()
        .map_err(|error| format!("{context}: source sheet stat failed: {error}"))?;
    if metadata.len() > 64 * 1024 * 1024 {
        return Err(format!("{context}: source sheet exceeds asset limit"));
    }
    let mut header = [0_u8; 24];
    std::fs::File::open(&canonical)
        .and_then(|mut file| file.read_exact(&mut header))
        .map_err(|error| format!("{context}: source PNG header unreadable: {error}"))?;
    if header.starts_with(b"version https://git-lfs") {
        return Err(format!(
            "{context}: source sheet is an unhydrated Git LFS pointer"
        ));
    }
    if &header[..8] != b"\x89PNG\r\n\x1a\n" || &header[12..16] != b"IHDR" {
        return Err(format!("{context}: source sheet is not a PNG"));
    }
    let png_width = u32::from_be_bytes(header[16..20].try_into().unwrap());
    let png_height = u32::from_be_bytes(header[20..24].try_into().unwrap());
    if width
        .checked_mul(10)
        .is_none_or(|needed| png_width < needed)
        || height
            .checked_mul(8)
            .is_none_or(|needed| png_height < needed)
    {
        return Err(format!(
            "{context}: source sheet cannot hold its declared grid"
        ));
    }
    Ok(Layer {
        sheet: sheet.to_owned(),
        frame_width: width,
        frame_height: height,
        center_x,
        center_y,
    })
}

fn signed(object: &Map<String, Value>, key: &str, context: &str) -> Result<i64, String> {
    required(object, key, context)?
        .as_i64()
        .ok_or_else(|| format!("{context}: {key} must be i64"))
}
