//! Build-only index of the precompiled typed map frames in `assets/maps`.
//!
//! Each `*.fbs` file is a size-prefixed `S2cWrapper` holding one
//! `S2cMapResource`. The build reads only the wrapper discriminant and the
//! resource's `map` name (field 0), then emits a sorted name -> file table.
//! Anything else fails the build rather than producing a partial table.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, String>;

/// The 1-based `AnyS2c` member index of `S2cMapResource` in `wrapper.fbs`.
pub fn map_resource_discriminant(schema: &str) -> Result<u8> {
    let union = schema
        .split_once("union AnyS2c")
        .and_then(|(_, rest)| rest.split_once('{'))
        .and_then(|(_, rest)| rest.split_once('}'))
        .map(|(body, _)| body)
        .ok_or("wrapper.fbs has no AnyS2c union")?;
    let index = union
        .lines()
        .map(|line| {
            line.split("//")
                .next()
                .unwrap_or("")
                .trim()
                .trim_end_matches(',')
        })
        .filter(|name| !name.is_empty())
        .position(|name| name == "S2cMapResource")
        .ok_or("AnyS2c has no S2cMapResource member")?;
    u8::try_from(index + 1).map_err(|_| "AnyS2c discriminant exceeds u8".into())
}

fn u16_at(bytes: &[u8], at: usize) -> Result<u16> {
    let raw = bytes.get(at..at + 2).ok_or("truncated FlatBuffer")?;
    Ok(u16::from_le_bytes([raw[0], raw[1]]))
}

fn u32_at(bytes: &[u8], at: usize) -> Result<usize> {
    let raw = bytes.get(at..at + 4).ok_or("truncated FlatBuffer")?;
    Ok(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize)
}

/// Absolute position of table field `slot`, or `None` when absent.
fn field(bytes: &[u8], table: usize, slot: usize) -> Result<Option<usize>> {
    let raw = bytes.get(table..table + 4).ok_or("truncated FlatBuffer")?;
    let soffset = i32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as i64;
    let vtable = usize::try_from(table as i64 - soffset).map_err(|_| "bad vtable offset")?;
    let vtable_len = usize::from(u16_at(bytes, vtable)?);
    let entry = 4 + slot * 2;
    if entry + 2 > vtable_len {
        return Ok(None);
    }
    let offset = usize::from(u16_at(bytes, vtable + entry)?);
    Ok((offset != 0).then_some(table + offset))
}

/// The `map` name of one size-prefixed `S2cMapResource` frame.
pub fn map_name(frame: &[u8], discriminant: u8) -> Result<String> {
    let size = u32_at(frame, 0)?;
    let bytes = frame.get(4..).ok_or("truncated FlatBuffer")?;
    if size != bytes.len() {
        return Err("size prefix does not match the file length".into());
    }
    let root = u32_at(bytes, 0)?;
    let kind = field(bytes, root, 0)?.ok_or("wrapper has no msg_type")?;
    if bytes.get(kind).copied() != Some(discriminant) {
        return Err("wrapper is not an S2cMapResource".into());
    }
    let msg = field(bytes, root, 1)?.ok_or("wrapper has no msg")?;
    let resource = msg + u32_at(bytes, msg)?;
    let name = field(bytes, resource, 0)?.ok_or("map resource has no name")?;
    let string = name + u32_at(bytes, name)?;
    let len = u32_at(bytes, string)?;
    let raw = bytes
        .get(string + 4..string + 4 + len)
        .ok_or("truncated map name")?;
    let name = std::str::from_utf8(raw).map_err(|_| "map name is not UTF-8")?;
    if name.is_empty() {
        return Err("map name is empty".into());
    }
    Ok(name.to_owned())
}

/// Index every `assets/maps/*.fbs` file; returns the files read.
pub fn write_typed_index(assets: &Path, schema: &Path, output: &Path) -> Result<Vec<PathBuf>> {
    let schema_text = std::fs::read_to_string(schema)
        .map_err(|error| format!("read {}: {error}", schema.display()))?;
    let discriminant = map_resource_discriminant(&schema_text)?;
    let maps_dir = assets.join("maps");
    let mut files = std::fs::read_dir(&maps_dir)
        .map_err(|error| format!("read {}: {error}", maps_dir.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("fbs"))
        .collect::<Vec<_>>();
    files.sort();
    let mut index = BTreeMap::new();
    for path in &files {
        let file_name = path
            .file_name()
            .and_then(|value| value.to_str())
            .ok_or_else(|| format!("non-UTF-8 map file {}", path.display()))?;
        let frame =
            std::fs::read(path).map_err(|error| format!("read {}: {error}", path.display()))?;
        let name = map_name(&frame, discriminant)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        if index
            .insert(name.clone(), format!("maps/{file_name}"))
            .is_some()
        {
            return Err(format!("duplicate typed map name {name:?}"));
        }
    }
    if index.is_empty() {
        return Err(format!("no typed maps in {}", maps_dir.display()));
    }
    let mut source = String::from("pub const PACKAGE_MAP_FILES: &[(&str, &str)] = &[\n");
    for (name, file) in &index {
        writeln!(source, "    ({name:?}, {file:?}),").map_err(|_| "format map index")?;
    }
    source.push_str("];\n");
    std::fs::write(output, source).map_err(|error| format!("write map index: {error}"))?;
    Ok(files)
}
