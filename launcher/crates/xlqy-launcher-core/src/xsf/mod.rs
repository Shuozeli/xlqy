//! Install-time "XSF" sprite conversion (docs/desktop-smoothness.md, XSF).
//!
//! The desktop client crops every actor, mount and player-effect frame out
//! of a PNG sheet, so the first frame of a sheet waits for the whole PNG to
//! decode (on the WASM main thread for sheets the browser worker cannot
//! take). Downloads stay PNG; right after an install (or a repair) has
//! verified the version tree, this step decodes every declared grid sheet
//! once ([`sheets`]) and writes it as one pack of small zstd frames the
//! client decodes in well under a millisecond:
//!
//! ```text
//! content/assets/xsf/<sheet path without .png>.xsp   one pack per sheet
//! content/assets/xsf/index.txt                       written last
//! content/assets/xsf/sums.txt                        afterwards, for the checks (`packs`)
//! ```
//!
//! All integers are little-endian.
//!
//! **Sheet pack** (`.xsp`): `XSP1` | u16 cell_w | u16 cell_h | u16 cols |
//! u16 rows | u8 kind (1 = indexed, 4 = RGBA) | u16 pal_len | pal_len x RGBA
//! (PLTE + tRNS exactly as png's ALPHA transform expands them; an index past
//! the palette is opaque black) | u16 ref_count | ref_count x (u16 len |
//! UTF-8 `assets/`-relative PNG path of another converted sheet) |
//! cols * rows x (u16 pack | u32 offset | u32 len), row-major (direction
//! row, frame column) | frame blobs. `pack` 0 is this file, k the k-th
//! referenced sheet's pack; `offset` counts from the start of that pack's
//! frame blobs. Each distinct frame is stored once across all packs (in the
//! first sheet that produced it; on the real art no sheet references more
//! than one other pack): recoloured or re-declared sheets share their cells.
//!
//! **Frame blob**: `XSF1` | u8 kind | u8 flags (0) | u16 x0 | u16 y0 | u16 w |
//! u16 h | background (kind 1: u8 index, kind 4: RGBA) | u32 raw_len | zstd
//! (level 3, no dictionary) of the w x h box, 1 byte per pixel (kind 1) or 4
//! (kind 4). The background is the cell's most common fully transparent
//! value (or its most common value when none is transparent); the box is the
//! bounding box of the other pixels (w = h = 0 when there are none). Decoding
//! fills the cell with the background, then the box. A frame holds no
//! palette, so cells with the same indices are shared across palettes.
//!
//! **List** (`index.txt`): [`INDEX_HEADER`], then the `assets/`-relative PNG
//! path of every converted sheet, one per line. A sheet whose pack, or a
//! pack it references, could not be written is left out.
//!
//! The same step then packs the map images (ground tiles, map objects,
//! minimaps) pre-decoded, one pack per image directory ([`maps`],
//! `content/assets/xsm/`).
//!
//! The step is an optimisation only: a sheet that fails is logged and left
//! out of the list, a failure of the whole step is logged and the install
//! goes on, and only a cancel stops the install. Extra files are ignored by
//! [`crate::verify::verify_tree`]; the tree lives and dies with its version
//! directory.

mod encode;
pub mod maps;
pub mod sheets;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use anyhow::{Context, Result};

use crate::error::{fail, kind_of, Kind};
use crate::fsutil::{free_space, remove_tree};
use crate::launch::CONTENT_SUBDIR;
use crate::progress::{Phase, Progress};

pub use maps::{convert_maps, has_map_images, is_map_image, maps_index_path, MapReport, MAPS_DIR, MAPS_INDEX_HEADER};
pub use sheets::{declared_sheets, Grid, SheetSpec, SPRITES_JSON};

/// Output, relative to the content root.
pub const XSF_DIR: &str = "assets/xsf";
/// The #129 per-frame PNG split this format replaces; removed when found.
pub const LEGACY_SPLIT_DIR: &str = "assets/split";
pub const INDEX_FILE: &str = "index.txt";
/// First line of `index.txt`; the client ignores a list with another one.
pub const INDEX_HEADER: &str = "xlqy-xsf 2";
pub const PACK_MAGIC: &[u8; 4] = b"XSP1";
pub const FRAME_MAGIC: &[u8; 4] = b"XSF1";
pub const KIND_INDEXED: u8 = 1;
pub const KIND_RGBA: u8 = 4;
const ZSTD_LEVEL: i32 = 3;
/// Free space below which the step is skipped (the converted tree of the
/// real content is smaller than its PNG sheets; see docs/desktop-smoothness.md).
const MIN_FREE_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Clone, Debug, Default)]
pub struct XsfReport {
    pub sheets_declared: usize,
    pub sheets_converted: usize,
    pub frames: u64,
    pub unique_frames: u64,
    /// Bytes of all packs (frames plus headers).
    pub bytes_written: u64,
    /// PNG bytes of the declared sheets that exist.
    pub source_bytes: u64,
    /// `<path>: reason` of every sheet left out after an error.
    pub failed: Vec<String>,
}

/// `xsf/<path without .png>.xsp` under `out`.
pub fn sheet_pack_path(out: &Path, sheet: &str) -> PathBuf {
    out.join(format!("{}.xsp", sheet.strip_suffix(".png").unwrap_or(sheet)))
}

/// Convert every declared sheet under `content` into `out` (normally
/// `content/assets/xsf`, which is replaced). Per-sheet errors are logged and
/// reported; `Err` means the step as a whole failed (or was cancelled,
/// [`Kind::Cancelled`]), and `out` is then removed.
pub fn convert_sheets(
    content: &Path,
    out: &Path,
    threads: usize,
    progress: Option<&Progress>,
    log: &(dyn Fn(&str) + Sync),
) -> Result<XsfReport> {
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
) -> Result<XsfReport> {
    let (specs, notes) = declared_sheets(content)?;
    for note in &notes {
        log(&format!("xsf: {note}; left out"));
    }
    remove_tree(out)?;
    fs::create_dir_all(out).with_context(|| format!("create {}", out.display()))?;
    let table = encode::FrameTable::default();
    let assets = content.join("assets");
    let sources: Vec<(SheetSpec, PathBuf, u64)> = specs
        .into_iter()
        .filter_map(|spec| {
            let path = assets.join(&spec.path);
            let size = fs::metadata(&path).ok().filter(|m| m.is_file())?.len();
            Some((spec, path, size))
        })
        .collect::<Vec<_>>();
    // Largest first, so one big sheet does not finish alone at the end.
    let mut sources = sources;
    sources.sort_by(|a, b| b.2.cmp(&a.2));
    let source_bytes = sources.iter().map(|s| s.2).sum();
    if let Some(p) = progress {
        p.reset(source_bytes, sources.len() as u64);
    }
    let next = AtomicUsize::new(0);
    // (sources index, frames, pack bytes, referenced sources indexes)
    let done: Mutex<Vec<(usize, u64, u64, Vec<usize>)>> = Mutex::new(Vec::new());
    let failed: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let path_of = |i: usize| sources[i].0.path.clone();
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
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((spec, path, size)) = sources.get(i) else {
                        return;
                    };
                    let xsp = sheet_pack_path(out, &spec.path);
                    let result = fs::read(path)
                        .with_context(|| format!("read {}", path.display()))
                        .and_then(|bytes| {
                            encode::convert_sheet(&bytes, spec.grid, i, &path_of, &xsp, &table, &mut compressor, &cancelled)
                        });
                    match result {
                        Ok(Some(sheet)) => {
                            done.lock().unwrap().push((i, sheet.frames, sheet.pack_bytes, sheet.refs));
                        }
                        Ok(None) => return,
                        Err(e) => {
                            let _ = fs::remove_file(&xsp);
                            let line = format!("{}: {e:#}", spec.path);
                            log(&format!("xsf: {line}; the client crops this sheet instead"));
                            failed.lock().unwrap().push(line);
                        }
                    }
                    if let Some(p) = progress {
                        p.add_bytes(*size);
                        p.blobs_done.fetch_add(1, Ordering::Relaxed);
                    }
                }
            });
        }
    });
    if cancelled() {
        return Err(fail(Kind::Cancelled, "image optimisation cancelled"));
    }
    let mut sheets = done.into_inner().unwrap_or_else(|p| p.into_inner());
    let mut failed = failed.into_inner().unwrap_or_else(|p| p.into_inner());
    // A pack pointing at a sheet that failed (after other sheets had found
    // its frames) cannot be read: leave it out too, until nothing changes.
    loop {
        let written: std::collections::HashSet<usize> = sheets.iter().map(|s| s.0).collect();
        let (keep, broken): (Vec<_>, Vec<_>) =
            sheets.into_iter().partition(|s| s.3.iter().all(|r| written.contains(r)));
        sheets = keep;
        if broken.is_empty() {
            break;
        }
        for (i, ..) in broken {
            let path = &sources[i].0.path;
            let _ = fs::remove_file(sheet_pack_path(out, path));
            let line = format!("{path}: shares frames with a sheet that failed");
            log(&format!("xsf: {line}; the client crops this sheet instead"));
            failed.push(line);
        }
    }
    let mut paths: Vec<String> = sheets.iter().map(|s| sources[s.0].0.path.clone()).collect();
    paths.sort();
    write_index(out, &paths)?;
    failed.sort();
    Ok(XsfReport {
        sheets_declared: sources.len(),
        sheets_converted: sheets.len(),
        frames: sheets.iter().map(|s| s.1).sum(),
        unique_frames: table.unique.load(Ordering::Relaxed),
        bytes_written: sheets.iter().map(|s| s.2).sum(),
        source_bytes,
        failed,
    })
}

/// `index.txt`, written to a temporary name and renamed into place.
fn write_index(out: &Path, sheets: &[String]) -> Result<()> {
    let mut text = String::from(INDEX_HEADER);
    text.push('\n');
    for path in sheets {
        text.push_str(path);
        text.push('\n');
    }
    let tmp = out.join(format!("{INDEX_FILE}.tmp"));
    fs::write(&tmp, text).with_context(|| format!("write {}", tmp.display()))?;
    fs::rename(&tmp, out.join(INDEX_FILE)).context("rename xsf index")?;
    Ok(())
}

/// The XSF list of an installed or staged version tree.
pub fn index_path(version_dir: &Path) -> PathBuf {
    version_dir.join(CONTENT_SUBDIR).join(XSF_DIR).join(INDEX_FILE)
}

/// Whether `version_dir` declares actor sheets (a game content tree).
pub fn has_sprites(version_dir: &Path) -> bool {
    version_dir.join(CONTENT_SUBDIR).join(SPRITES_JSON).is_file()
}

/// Remove the #129 per-frame PNG split of a version tree, if any.
pub fn remove_legacy_split(version_dir: &Path, log: &(dyn Fn(&str) + Sync)) {
    let split = version_dir.join(CONTENT_SUBDIR).join(LEGACY_SPLIT_DIR);
    if fs::symlink_metadata(&split).is_ok() {
        match remove_tree(&split) {
            Ok(()) => log("xsf: removed the old per-frame PNG split"),
            Err(e) => log(&format!("xsf: could not remove the old split: {e:#}")),
        }
    }
}

/// The install step: convert the declared sheets of `version_dir`, then
/// pack its map images ([`maps`]). Never fails the caller except on cancel;
/// every other problem is logged and the client decodes the PNGs itself.
pub fn optimize_version(
    version_dir: &Path,
    threads: usize,
    progress: &Progress,
    log: &(dyn Fn(&str) + Sync),
) -> Result<()> {
    optimize_steps(version_dir, threads, progress, log, Steps { sprites: true, maps: true })
}

/// The repair step: redo only the conversions whose list is missing (a
/// version installed by an older launcher, or a tree someone deleted).
pub fn optimize_missing(
    version_dir: &Path,
    threads: usize,
    progress: &Progress,
    log: &(dyn Fn(&str) + Sync),
) -> Result<()> {
    let steps = Steps {
        sprites: !index_path(version_dir).is_file(),
        maps: !maps_index_path(version_dir).is_file(),
    };
    optimize_steps(version_dir, threads, progress, log, steps)
}

/// Whether a version tree lacks a conversion it could have.
pub fn missing_steps(version_dir: &Path) -> bool {
    (has_sprites(version_dir) && !index_path(version_dir).is_file())
        || (has_map_images(version_dir) && !maps_index_path(version_dir).is_file())
}

#[derive(Clone, Copy)]
struct Steps {
    sprites: bool,
    maps: bool,
}

fn optimize_steps(
    version_dir: &Path,
    threads: usize,
    progress: &Progress,
    log: &(dyn Fn(&str) + Sync),
    steps: Steps,
) -> Result<()> {
    remove_legacy_split(version_dir, log);
    let sprites = steps.sprites && has_sprites(version_dir);
    let maps = steps.maps && has_map_images(version_dir);
    if !sprites && !maps {
        return Ok(());
    }
    progress.set_phase(Phase::Optimizing);
    let content = version_dir.join(CONTENT_SUBDIR);
    // Never fill the disk the commit (installed.xst) still has to write.
    if let Some(free) = free_space(version_dir) {
        if free < MIN_FREE_BYTES {
            log(&format!("xsf: skipped, only {free} bytes free"));
            return Ok(());
        }
    }
    if sprites {
        let started = Instant::now();
        match convert_sheets(&content, &content.join(XSF_DIR), threads, Some(progress), log)
            .inspect(|_| crate::packs::seal(&content.join(XSF_DIR), log))
        {
            Ok(r) => log(&format!(
                "xsf: {} of {} sheets, {} frames ({} unique), {} bytes from {} PNG bytes in {:.1} s ({} failed)",
                r.sheets_converted,
                r.sheets_declared,
                r.frames,
                r.unique_frames,
                r.bytes_written,
                r.source_bytes,
                started.elapsed().as_secs_f64(),
                r.failed.len()
            )),
            Err(e) if kind_of(&e) == Kind::Cancelled => return Err(e),
            Err(e) => log(&format!("xsf: skipped ({e:#}); the client crops the sheets instead")),
        }
    }
    if maps {
        if let Some(free) = free_space(version_dir) {
            if free < MIN_FREE_BYTES {
                log(&format!("xsm: skipped, only {free} bytes free"));
                return Ok(());
            }
        }
        let started = Instant::now();
        match convert_maps(&content, &content.join(MAPS_DIR), threads, Some(progress), log)
            .inspect(|_| crate::packs::seal(&content.join(MAPS_DIR), log))
        {
            Ok(r) => log(&format!(
                "xsm: {} packs, {} images, {} bytes from {} image bytes in {:.1} s ({} failed)",
                r.packs,
                r.images,
                r.bytes_written,
                r.source_bytes,
                started.elapsed().as_secs_f64(),
                r.failed.len()
            )),
            Err(e) if kind_of(&e) == Kind::Cancelled => return Err(e),
            Err(e) => log(&format!("xsm: skipped ({e:#}); the client decodes the map images instead")),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
