//! Build-time: every typed map frame (`assets/maps/*.fbs`, size-prefixed
//! `S2cMapResource`) → one slim `WebMapNavDigest` file named by its content
//! hash (`nav/<16 hex>.fbs`, immutable on the static site), plus the sorted
//! `PACKAGE_MAP_FILES` name → file table compiled into the facade. Any frame
//! that does not decode or reduce fails the build.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use xlqy_core::MapNavDigest;
use xlqy_wire::S2cKind;

type Result<T> = std::result::Result<T, String>;

/// FNV-1a 64: a stable content hash for cache-busting file names.
fn content_hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

pub fn write(maps_dir: &Path, nav_dir: &Path, table: &Path) -> Result<()> {
    let mut frames = std::fs::read_dir(maps_dir)
        .map_err(|error| format!("read {}: {error}", maps_dir.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("fbs"))
        .collect::<Vec<_>>();
    frames.sort();
    let _ = std::fs::remove_dir_all(nav_dir);
    std::fs::create_dir_all(nav_dir).map_err(|error| format!("{}: {error}", nav_dir.display()))?;
    let mut index = BTreeMap::new();
    let mut bg_index = BTreeMap::new();
    let mut fbs_index = BTreeMap::new();
    for path in &frames {
        let frame = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let S2cKind::MapResource(resource) = xlqy_wire::decode_s2c(&frame) else {
            return Err(format!("{}: not a typed S2cMapResource frame", path.display()));
        };
        if resource.map.is_empty() {
            return Err(format!("{}: map resource has no name", path.display()));
        }
        let digest = MapNavDigest::from_resource(&resource)
            .map_err(|error| format!("{}: {error:?}", path.display()))?;
        let bytes = xlqy_wire::encode_map_nav_digest(&digest);
        if xlqy_wire::decode_map_nav_digest(&bytes).as_ref() != Some(&digest) {
            return Err(format!("{}: digest does not round-trip", path.display()));
        }
        let file = format!("{:016x}.fbs", content_hash(&bytes));
        std::fs::write(nav_dir.join(&file), &bytes)
            .map_err(|error| format!("{file}: {error}"))?;
        if index.insert(digest.map.clone(), format!("nav/{file}")).is_some() {
            return Err(format!("duplicate typed map name {:?}", digest.map));
        }
        // The full typed map frame (tiles, ground and scene objects) the
        // touch renderer loads, and the mobile backdrop when one exists.
        if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
            fbs_index.insert(digest.map.clone(), format!("static/maps/{stem}.fbs"));
            if maps_dir.join(format!("{stem}.jpg")).is_file() {
                bg_index.insert(digest.map.clone(), format!("art/m/{stem}.webp"));
            }
        }
    }
    if index.is_empty() {
        return Err(format!("no typed maps in {}", maps_dir.display()));
    }
    write_table(&index, &bg_index, &fbs_index, table)
}

/// Fallback for open-source checkouts without `assets/maps/`: verify and copy
/// prebuilt numeric `WebMapNavDigest` FlatBuffers files from
/// `data/maps/nav_digests/`.
pub fn write_prebuilt(prebuilt_dir: &Path, nav_dir: &Path, table: &Path) -> Result<()> {
    let mut files = std::fs::read_dir(prebuilt_dir)
        .map_err(|error| format!("read {}: {error}", prebuilt_dir.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("fbs"))
        .collect::<Vec<_>>();
    files.sort();
    let _ = std::fs::remove_dir_all(nav_dir);
    std::fs::create_dir_all(nav_dir).map_err(|error| format!("{}: {error}", nav_dir.display()))?;
    let mut index = BTreeMap::new();
    for path in &files {
        let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let digest = xlqy_wire::decode_map_nav_digest(&bytes)
            .ok_or_else(|| format!("{}: not a valid WebMapNavDigest frame", path.display()))?;
        if digest.map.is_empty() {
            return Err(format!("{}: map digest has no name", path.display()));
        }
        let file = format!("{:016x}.fbs", content_hash(&bytes));
        std::fs::write(nav_dir.join(&file), &bytes)
            .map_err(|error| format!("{file}: {error}"))?;
        if index.insert(digest.map.clone(), format!("nav/{file}")).is_some() {
            return Err(format!("duplicate prebuilt map name {:?}", digest.map));
        }
    }
    if index.is_empty() {
        return Err(format!("no prebuilt nav digests in {}", prebuilt_dir.display()));
    }
    write_table(&index, &BTreeMap::new(), &BTreeMap::new(), table)
}

fn write_table(
    index: &BTreeMap<String, String>,
    bg_index: &BTreeMap<String, String>,
    fbs_index: &BTreeMap<String, String>,
    table: &Path,
) -> Result<()> {
    let mut source = String::new();
    for (name, rows) in [
        ("PACKAGE_MAP_FILES", index),
        ("PACKAGE_MAP_BG_FILES", bg_index),
        ("PACKAGE_MAP_FBS_FILES", fbs_index),
    ] {
        writeln!(source, "pub const {name}: &[(&str, &str)] = &[").expect("write to string");
        for (map, file) in rows {
            writeln!(source, "    ({map:?}, {file:?}),").expect("write to string");
        }
        source.push_str("];\n");
    }
    std::fs::write(table, source).map_err(|error| format!("{}: {error}", table.display()))
}
