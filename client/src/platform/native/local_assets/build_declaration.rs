//! Build-only decoder for the versioned source registry.
//! This file is included by `client/build.rs`, not by the runtime client.

use std::collections::{BTreeMap, BTreeSet};
#[cfg(not(test))]
use std::fmt::Write as _;
use std::path::{Component, Path};

type Result<T> = std::result::Result<T, String>;

#[path = "build_declaration/png.rs"]
mod png;

struct Cursor<'a> {
    source: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn new(source: &'a [u8]) -> Self {
        Self { source, at: 0 }
    }

    fn space(&mut self) {
        while matches!(self.source.get(self.at), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.at += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        self.space();
        if self.source.get(self.at) == Some(&byte) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, byte: u8) -> Result<()> {
        self.eat(byte)
            .then_some(())
            .ok_or_else(|| "malformed asset registry declaration".to_owned())
    }

    fn string(&mut self) -> Result<String> {
        self.space();
        let start = self.at;
        if self.source.get(self.at) != Some(&b'"') {
            return Err("asset registry value must be a JSON string".into());
        }
        self.at += 1;
        while let Some(&byte) = self.source.get(self.at) {
            match byte {
                b'\\' => {
                    self.at += 2;
                    if self.at > self.source.len() {
                        return Err("unterminated asset registry escape".into());
                    }
                }
                b'"' => {
                    self.at += 1;
                    return serde_json::from_slice(&self.source[start..self.at])
                        .map_err(|error| format!("invalid asset registry string: {error}"));
                }
                _ => self.at += 1,
            }
        }
        Err("unterminated asset registry string".into())
    }

    fn object_key(&mut self, first: bool) -> Result<Option<String>> {
        if self.eat(b'}') {
            return Ok(None);
        }
        if !first {
            self.expect(b',')?;
        }
        let key = self.string()?;
        self.expect(b':')?;
        Ok(Some(key))
    }

    fn schema_version_one(&mut self) -> Result<()> {
        self.space();
        if self.source.get(self.at) != Some(&b'1') {
            return Err("unsupported asset registry schema version".into());
        }
        self.at += 1;
        if !matches!(
            self.source.get(self.at),
            None | Some(b' ' | b'\n' | b'\r' | b'\t' | b',' | b'}')
        ) {
            return Err("asset registry schema version must be integer 1".into());
        }
        Ok(())
    }

    fn entries(&mut self) -> Result<BTreeMap<String, String>> {
        self.expect(b'{')?;
        let mut entries = BTreeMap::new();
        let mut first = true;
        while let Some(id) = self.object_key(first)? {
            let path = self.string()?;
            if entries.insert(id.clone(), path).is_some() {
                return Err(format!("duplicate asset registry id {id:?}"));
            }
            first = false;
        }
        if entries.is_empty() {
            return Err("asset registry entries must not be empty".into());
        }
        Ok(entries)
    }
}

pub fn decode_registry(source: &[u8]) -> Result<BTreeMap<String, String>> {
    let mut cursor = Cursor::new(source);
    cursor.expect(b'{')?;
    let mut format = None;
    let mut version = false;
    let mut entries = None;
    let mut first = true;
    while let Some(key) = cursor.object_key(first)? {
        match key.as_str() {
            "format" if format.is_none() => format = Some(cursor.string()?),
            "schema_version" if !version => {
                cursor.schema_version_one()?;
                version = true;
            }
            "entries" if entries.is_none() => entries = Some(cursor.entries()?),
            "format" | "schema_version" | "entries" => {
                return Err(format!("duplicate asset registry field {key:?}"));
            }
            _ => return Err(format!("unknown asset registry field {key:?}")),
        }
        first = false;
    }
    cursor.space();
    if cursor.at != source.len() {
        return Err("trailing asset registry data".into());
    }
    if format.as_deref() != Some("xlqy-asset-registry") || !version {
        return Err("unsupported asset registry format or schema version".into());
    }
    entries.ok_or_else(|| "missing asset registry entries".into())
}

pub fn validate_package(root: &Path, entries: &BTreeMap<String, String>) -> Result<()> {
    let root = root
        .canonicalize()
        .map_err(|error| format!("asset package root is unreadable: {error}"))?;
    if !root.is_dir() {
        return Err("asset package root is not a directory".into());
    }
    let mut checked_png_paths = BTreeSet::new();
    for (id, relative) in entries {
        for value in [id, relative] {
            if value.is_empty()
                || value.starts_with('/')
                || value
                    .chars()
                    .any(|ch| ch.is_control() || matches!(ch, '\\' | '%' | '?' | '#' | ':'))
                || value
                    .split('/')
                    .any(|part| part.is_empty() || part == "." || part == "..")
            {
                return Err(format!("unsafe asset package entry {id:?}"));
            }
        }
        let mut target = root.clone();
        for part in Path::new(relative).components() {
            let Component::Normal(name) = part else {
                return Err(format!("unsafe asset path for {id:?}"));
            };
            target.push(name);
            let metadata = std::fs::symlink_metadata(&target)
                .map_err(|_| format!("asset {id:?} is missing from the package"))?;
            if metadata.file_type().is_symlink() {
                return Err(format!("asset {id:?} follows a symlink"));
            }
        }
        let canonical = target
            .canonicalize()
            .map_err(|_| format!("asset {id:?} is unreadable"))?;
        if !canonical.starts_with(&root) || !canonical.is_file() {
            return Err(format!("asset {id:?} escapes the package or is not a file"));
        }
        if relative
            .rsplit_once('.')
            .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("png"))
            && checked_png_paths.insert(relative)
        {
            png::validate_ihdr(&canonical, id)?;
        }
    }
    Ok(())
}

// Build-script only: the client binary compiles this file just for its tests.
#[cfg(not(test))]
pub fn write_typed_entries(output: &Path, entries: &BTreeMap<String, String>) -> Result<()> {
    let mut source = String::from("pub const PACKAGE_ASSET_ENTRIES: &[(&str, &str)] = &[\n");
    for (id, path) in entries {
        writeln!(source, "    ({id:?}, {path:?}),")
            .map_err(|_| "cannot format typed asset registry".to_owned())?;
    }
    source.push_str("];\n");
    writeln!(
        source,
        "pub const PACKAGE_ASSET_ENTRY_COUNT: usize = {};",
        entries.len()
    )
    .map_err(|_| "cannot format typed asset registry count".to_owned())?;
    std::fs::write(output, source)
        .map_err(|error| format!("failed to write typed asset registry: {error}"))
}

#[cfg(test)]
#[path = "build_declaration_tests.rs"]
mod tests;
