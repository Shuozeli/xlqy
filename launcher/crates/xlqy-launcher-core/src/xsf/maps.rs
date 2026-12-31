//! Install-time map image packs (docs/desktop-smoothness.md, map packs).
//!
//! Entering a map draws a screen of ground tiles and the map's objects, and
//! the desktop client used to fetch and decode each of those PNGs on its
//! own. Right after the sprite step ([`super`]) this step stores them
//! pre-decoded and grouped, so a map change reads a handful of files and
//! decodes with zstd only:
//!
//! ```text
//! content/assets/xsm/tiles/<set>.xmp          the PNGs directly in assets/tiles/<set>/
//! content/assets/xsm/img/<dir>.xmp            the PNGs directly in assets/img/<dir>/
//! content/assets/xsm/index.txt                written last
//! ```
//!
//! The minimap JPEGs stay as they are: the browser decodes them off the main
//! thread, and only libjpeg-turbo (a C library) reproduces its pixels
//! exactly; the client's own cost there was the main-thread copy, which it
//! now does in one budgeted step.
//!
//! **Map pack** (`.xmp`, little-endian): `XMP1` | u32 count | count x (u16
//! len | UTF-8 file name | u32 offset | u32 len), sorted by name | the
//! images. `offset` counts from the start of the images. Each image is a
//! complete one-cell sprite pack (`XSP1`, [`super`]) without references: an
//! indexed PNG keeps its indices and palette exactly as the sprite packs do,
//! other PNGs are stored as RGBA. A blob decodes to the RGBA of the client's
//! own PNG decode.
//!
//! **List** (`index.txt`): [`MAPS_INDEX_HEADER`], then the `assets/`-relative
//! directory of every pack written. An image that cannot be converted is
//! left out of its pack, a pack that cannot be written is left out of the
//! list; the client decodes those images itself.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use anyhow::{anyhow, bail, Context, Result};

use super::encode::{self, FrameTable};
use super::sheets::Grid;
use crate::fsutil::remove_tree;
use crate::progress::Progress;

/// Output, relative to the content root.
pub const MAPS_DIR: &str = "assets/xsm";
/// First line of `index.txt`; the client ignores a list with another one.
pub const MAPS_INDEX_HEADER: &str = "xlqy-xsm 1";
pub const MAP_PACK_MAGIC: &[u8; 4] = b"XMP1";
/// `assets/` subdirectories whose PNGs are packed per directory.
const IMAGE_ROOTS: [&str; 2] = ["tiles", "img"];

/// The images of one pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// `assets/`-relative directory.
    pub key: String,
    /// (file name, path, size), sorted by name.
    pub files: Vec<(String, PathBuf, u64)>,
}

impl Group {
    fn bytes(&self) -> u64 {
        self.files.iter().map(|f| f.2).sum()
    }
}

#[derive(Clone, Debug, Default)]
pub struct MapReport {
    pub packs: usize,
    pub images: u64,
    pub source_bytes: u64,
    pub bytes_written: u64,
    /// `<path>: reason` of every image or pack left out.
    pub failed: Vec<String>,
}

/// `xsm/<key>.xmp` under `out`.
pub fn map_pack_path(out: &Path, key: &str) -> PathBuf {
    out.join(format!("{key}.xmp"))
}

fn utf8_name(path: &Path) -> Option<String> {
    path.file_name()?.to_str().map(str::to_owned)
}

/// Every pack the content tree calls for: one per directory under
/// `assets/tiles` and `assets/img` holding PNGs.
pub fn map_groups(content: &Path) -> Result<Vec<Group>> {
    let assets = content.join("assets");
    let mut groups = Vec::new();
    for root in IMAGE_ROOTS {
        let mut stack = vec![(assets.join(root), root.to_owned())];
        while let Some((dir, key)) = stack.pop() {
            let Ok(entries) = fs::read_dir(&dir) else { continue };
            let mut files = Vec::new();
            for entry in entries.flatten() {
                let path = entry.path();
                let Ok(kind) = entry.file_type() else { continue };
                let Some(name) = utf8_name(&path) else { continue };
                if kind.is_dir() {
                    stack.push((path, format!("{key}/{name}")));
                } else if kind.is_file() && name.ends_with(".png") {
                    let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    files.push((name, path, size));
                }
            }
            if !files.is_empty() {
                files.sort();
                groups.push(Group { key, files });
            }
        }
    }
    groups.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(groups)
}

/// Whether an `assets/`-relative path goes into a map pack.
pub fn is_map_image(path: &str) -> bool {
    path.ends_with(".png") && path.split_once('/').is_some_and(|(root, _)| IMAGE_ROOTS.contains(&root))
}

/// One PNG as a one-cell sprite pack (indexed: indices + palette).
fn image_pack(bytes: &[u8], compressor: &mut zstd::bulk::Compressor<'_>) -> Result<Vec<u8>> {
    let table = FrameTable::default();
    let no_refs = |_: usize| String::new();
    let one_cell = Grid::Counts { columns: 1, rows: 1 };
    match encode::sheet_pack(bytes, one_cell, 0, &no_refs, &table, compressor, &|| false)? {
        Some((pack, converted)) if converted.refs.is_empty() => Ok(pack),
        _ => bail!("not a single-cell pack"),
    }
}

/// The `.xmp` bytes of `group`; images that fail are reported in `failed`
/// and left out. `None` once cancelled.
fn group_pack(
    group: &Group,
    compressor: &mut zstd::bulk::Compressor<'_>,
    cancelled: &dyn Fn() -> bool,
    failed: &mut Vec<String>,
) -> Result<Option<(Vec<u8>, u64)>> {
    let mut images: BTreeMap<&str, Vec<u8>> = BTreeMap::new();
    for (name, path, _) in &group.files {
        if cancelled() {
            return Ok(None);
        }
        let result = fs::read(path)
            .with_context(|| format!("read {}", path.display()))
            .and_then(|bytes| image_pack(&bytes, compressor));
        match result {
            Ok(pack) => {
                images.insert(name, pack);
            }
            Err(e) => failed.push(format!("{}/{name}: {e:#}", group.key)),
        }
    }
    if images.is_empty() {
        bail!("no image could be converted");
    }
    let count = u32::try_from(images.len()).map_err(|_| anyhow!("too many images"))?;
    let table: usize = images.keys().map(|name| 10 + name.len()).sum();
    let mut out = Vec::with_capacity(8 + table + images.values().map(Vec::len).sum::<usize>());
    out.extend_from_slice(MAP_PACK_MAGIC);
    out.extend_from_slice(&count.to_le_bytes());
    let mut offset = 0_u64;
    for (name, pack) in &images {
        let len = u16::try_from(name.len()).map_err(|_| anyhow!("long file name"))?;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&u32::try_from(offset).map_err(|_| anyhow!("pack over 4 GiB"))?.to_le_bytes());
        out.extend_from_slice(&u32::try_from(pack.len()).map_err(|_| anyhow!("image over 4 GiB"))?.to_le_bytes());
        offset += pack.len() as u64;
    }
    for pack in images.values() {
        out.extend_from_slice(pack);
    }
    Ok(Some((out, u64::from(count))))
}

/// Convert every map image group under `content` into `out` (normally
/// `content/assets/xsm`, which is replaced). Per-image and per-pack errors
/// are logged and reported; `Err` means the step failed as a whole (or was
/// cancelled, [`crate::error::Kind::Cancelled`]), and `out` is then removed.
pub fn convert_maps(
    content: &Path,
    out: &Path,
    threads: usize,
    progress: Option<&Progress>,
    log: &(dyn Fn(&str) + Sync),
) -> Result<MapReport> {
    let result = convert_inner(content, out, threads, progress, log);
    if result.is_err() {
        let _ = remove_tree(out);
    }
    result
}

fn convert_inner(
    content: &Path,
    out: &Path,
    threads: usize,
    progress: Option<&Progress>,
    log: &(dyn Fn(&str) + Sync),
) -> Result<MapReport> {
    let mut groups = map_groups(content)?;
    remove_tree(out)?;
    fs::create_dir_all(out).with_context(|| format!("create {}", out.display()))?;
    // Largest first, so one big directory does not finish alone at the end.
    groups.sort_by_key(|g| std::cmp::Reverse(g.bytes()));
    let source_bytes = groups.iter().map(Group::bytes).sum();
    if let Some(p) = progress {
        p.reset(source_bytes, groups.len() as u64);
    }
    let next = AtomicUsize::new(0);
    // (key, images, pack bytes)
    let done: Mutex<Vec<(String, u64, u64)>> = Mutex::new(Vec::new());
    let failed: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let cancelled = || progress.is_some_and(|p| p.cancelled());
    std::thread::scope(|scope| {
        for _ in 0..threads.clamp(1, 16) {
            scope.spawn(|| {
                let mut compressor = match encode::compressor() {
                    Ok(c) => c,
                    Err(e) => {
                        failed.lock().unwrap().push(format!("worker: {e:#}"));
                        return;
                    }
                };
                loop {
                    if cancelled() {
                        return;
                    }
                    let Some(group) = groups.get(next.fetch_add(1, Ordering::Relaxed)) else {
                        return;
                    };
                    let mut lost = Vec::new();
                    let path = map_pack_path(out, &group.key);
                    let result = group_pack(group, &mut compressor, &cancelled, &mut lost).and_then(|pack| {
                        let Some((bytes, images)) = pack else { return Ok(None) };
                        if let Some(parent) = path.parent() {
                            fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
                        }
                        fs::write(&path, &bytes).with_context(|| format!("write {}", path.display()))?;
                        Ok(Some((images, bytes.len() as u64)))
                    });
                    for line in &lost {
                        log(&format!("xsm: {line}; the client decodes this image instead"));
                    }
                    failed.lock().unwrap().extend(lost);
                    match result {
                        Ok(Some((images, bytes))) => done.lock().unwrap().push((group.key.clone(), images, bytes)),
                        Ok(None) => return,
                        Err(e) => {
                            let _ = fs::remove_file(&path);
                            let line = format!("{}: {e:#}", group.key);
                            log(&format!("xsm: {line}; the client decodes these images instead"));
                            failed.lock().unwrap().push(line);
                        }
                    }
                    if let Some(p) = progress {
                        p.add_bytes(group.bytes());
                        p.blobs_done.fetch_add(1, Ordering::Relaxed);
                    }
                }
            });
        }
    });
    if cancelled() {
        return Err(crate::error::fail(crate::error::Kind::Cancelled, "image optimisation cancelled"));
    }
    let packs = done.into_inner().unwrap_or_else(|p| p.into_inner());
    let mut failed = failed.into_inner().unwrap_or_else(|p| p.into_inner());
    let mut keys: Vec<&str> = packs.iter().map(|p| p.0.as_str()).collect();
    keys.sort_unstable();
    write_index(out, &keys)?;
    failed.sort();
    Ok(MapReport {
        packs: packs.len(),
        images: packs.iter().map(|p| p.1).sum(),
        source_bytes,
        bytes_written: packs.iter().map(|p| p.2).sum(),
        failed,
    })
}

/// `index.txt`, written to a temporary name and renamed into place.
fn write_index(out: &Path, keys: &[&str]) -> Result<()> {
    let mut text = String::from(MAPS_INDEX_HEADER);
    text.push('\n');
    for key in keys {
        text.push_str(key);
        text.push('\n');
    }
    let tmp = out.join(format!("{}.tmp", super::INDEX_FILE));
    fs::write(&tmp, text).with_context(|| format!("write {}", tmp.display()))?;
    fs::rename(&tmp, out.join(super::INDEX_FILE)).context("rename xsm index")?;
    Ok(())
}

/// The map pack list of an installed or staged version tree.
pub fn maps_index_path(version_dir: &Path) -> PathBuf {
    version_dir.join(crate::launch::CONTENT_SUBDIR).join(MAPS_DIR).join(super::INDEX_FILE)
}

/// Whether `version_dir` has map images to pack (a game content tree).
pub fn has_map_images(version_dir: &Path) -> bool {
    let assets = version_dir.join(crate::launch::CONTENT_SUBDIR).join("assets");
    IMAGE_ROOTS.iter().any(|root| assets.join(root).is_dir())
}

#[cfg(test)]
mod tests;
