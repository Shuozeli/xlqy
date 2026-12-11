//! Install-time sprite-sheet splitting (docs/desktop-smoothness.md, 拆分超大精灵图).
//!
//! The desktop client crops each actor frame out of a PNG sheet. A sheet
//! larger than 4096 px on an edge or than 24 MiB decoded can use neither
//! the browser's worker decoder nor the client's decoded-sheet cache, so
//! every frame request decoded the whole PNG again on the WASM main thread.
//! Right after an install (or a repair) has verified the version tree, this
//! step writes every frame of such a sheet as its own small PNG:
//!
//! ```text
//! content/assets/split/<category>/<id>/<direction>_<frame>.png
//! content/assets/split/index.txt
//! ```
//!
//! `index.txt` is written last: a header line ([`INDEX_HEADER`]) and one line
//! per split sheet, `<category>/<id> <columns> <rows> <cell_w> <cell_h>`.
//! The client (when the Electron shell sets `asset-split=on`) reads a frame
//! from the split file only when its request names the same grid, and falls
//! back to the sheet for anything else. Each frame decodes to exactly the
//! RGBA the client's sheet crop (`client/.../frames/crop.rs`) gives: indexed
//! sheets stay indexed with the same PLTE/tRNS, other sheets keep the
//! decoder's 8-bit RGBA / gray+alpha output.
//!
//! The step is an optimisation only. A sheet that fails is logged and left
//! out of the index; a failure of the whole step is logged and the install
//! goes on. Only a cancel stops the install. Extra files are ignored by
//! [`crate::verify::verify_tree`], and the split tree lives and dies with its
//! version directory.

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufWriter, Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use anyhow::{anyhow, bail, Context, Result};
use png::{BitDepth, ColorType, Transformations};

use crate::error::{fail, kind_of, Kind};
use crate::fsutil::{free_space, remove_tree};
use crate::launch::CONTENT_SUBDIR;
use crate::progress::{Phase, Progress};

/// Declared actor sheets, relative to the content root.
pub const SPRITES_JSON: &str = "data/sprites/actor_sprites.json";
/// Split output, relative to the content root.
pub const SPLIT_DIR: &str = "assets/split";
pub const INDEX_FILE: &str = "index.txt";
/// First line of `index.txt`; the client ignores an index with another one.
pub const INDEX_HEADER: &str = "xlqy-sheet-split 1";

/// The browser worker decoder's edge limit (`native_decode.rs`).
pub const MAX_NATIVE_EDGE: u32 = 4096;
/// The client's decoded-sheet cache limit (`frames/sheet.rs`).
pub const MAX_CACHED_SHEET_BYTES: u64 = 24 * 1024 * 1024;
/// `crop.rs`: frame sides and decoded frame bytes it accepts.
const MAX_CELL_SIDE: u32 = 4096;
const MAX_FRAME_BYTES: u64 = 64 * 1024 * 1024;
/// Free space below which the step is skipped (the split tree of the real
/// content is far smaller; see the measurement in docs/desktop-smoothness.md).
const MIN_FREE_BYTES: u64 = 1024 * 1024 * 1024;
const CATEGORIES: [&str; 4] = ["enemies", "npcs", "pets", "summons"];

/// One declared sheet: `columns` = frames, `rows` = directions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetSpec {
    pub category: String,
    pub id: String,
    pub columns: u32,
    pub rows: u32,
}

impl SheetSpec {
    pub fn source(&self, content: &Path) -> PathBuf {
        content
            .join("assets")
            .join(&self.category)
            .join("sheets")
            .join(format!("{}.png", self.id))
    }
}

/// One split sheet: its index line fields and what was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SplitSheet {
    pub category: String,
    pub id: String,
    pub columns: u32,
    pub rows: u32,
    pub cell_width: u32,
    pub cell_height: u32,
    pub files: u64,
    pub bytes: u64,
}

impl SplitSheet {
    pub fn index_line(&self) -> String {
        format!(
            "{}/{} {} {} {} {}",
            self.category, self.id, self.columns, self.rows, self.cell_width, self.cell_height
        )
    }
}

#[derive(Clone, Debug, Default)]
pub struct SplitReport {
    pub sheets_declared: usize,
    pub sheets_split: usize,
    pub files_written: u64,
    pub bytes_written: u64,
    /// `<category>/<id>: reason` of every sheet left out after an error.
    pub failed: Vec<String>,
}

/// Whether the client can neither worker-decode nor cache this sheet.
pub fn oversized(width: u32, height: u32) -> bool {
    width.max(height) > MAX_NATIVE_EDGE
        || u64::from(width) * u64::from(height) * 4 > MAX_CACHED_SHEET_BYTES
}

/// Every unique sheet declared in `actor_sprites.json` (any object with a
/// known `category`, an `id`, `frames` and `dirs`, at any depth, so entries
/// and their `actions` alike). A sheet declared with two different grids
/// is left out (logged in the second list).
pub fn declared_sheets(json: &[u8]) -> Result<(Vec<SheetSpec>, Vec<String>)> {
    let value: serde_json::Value = serde_json::from_slice(json).context("parse actor_sprites.json")?;
    let mut found = BTreeMap::new();
    let mut conflicts = Vec::new();
    collect(&value, &mut found, &mut conflicts);
    for key in &conflicts {
        found.remove(key);
    }
    let specs = found
        .into_iter()
        .map(|((category, id), (columns, rows))| SheetSpec {
            category,
            id,
            columns,
            rows,
        })
        .collect();
    let conflicts = conflicts.into_iter().map(|(c, i)| format!("{c}/{i}")).collect();
    Ok((specs, conflicts))
}

type Found = BTreeMap<(String, String), (u32, u32)>;

fn collect(value: &serde_json::Value, found: &mut Found, conflicts: &mut Vec<(String, String)>) {
    match value {
        serde_json::Value::Object(map) => {
            let text = |k: &str| map.get(k).and_then(|v| v.as_str());
            let count = |k: &str| map.get(k).and_then(|v| v.as_u64()).and_then(|v| u32::try_from(v).ok());
            if let (Some(category), Some(id), Some(columns), Some(rows)) =
                (text("category"), text("id"), count("frames"), count("dirs"))
            {
                let valid_id = !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric());
                if CATEGORIES.contains(&category) && valid_id {
                    let key = (category.to_string(), id.to_string());
                    match found.get(&key) {
                        Some(&grid) if grid != (columns, rows) => {
                            if !conflicts.contains(&key) {
                                conflicts.push(key);
                            }
                        }
                        Some(_) => {}
                        None => {
                            found.insert(key, (columns, rows));
                        }
                    }
                }
            }
            for v in map.values() {
                collect(v, found, conflicts);
            }
        }
        serde_json::Value::Array(items) => {
            for v in items {
                collect(v, found, conflicts);
            }
        }
        _ => {}
    }
}

/// Split every oversized declared sheet under `content` into `out`
/// (normally `content/assets/split`, which is replaced). Per-sheet errors
/// are logged and reported; `Err` means the step as a whole failed (or
/// was cancelled, [`Kind::Cancelled`]), and `out` is then removed.
pub fn split_sheets(
    content: &Path,
    out: &Path,
    threads: usize,
    progress: Option<&Progress>,
    log: &(dyn Fn(&str) + Sync),
) -> Result<SplitReport> {
    let result = split_sheets_inner(content, out, threads, progress, log);
    if result.is_err() {
        let _ = remove_tree(out);
    }
    result
}

fn split_sheets_inner(
    content: &Path,
    out: &Path,
    threads: usize,
    progress: Option<&Progress>,
    log: &(dyn Fn(&str) + Sync),
) -> Result<SplitReport> {
    let json = fs::read(content.join(SPRITES_JSON)).context("read actor_sprites.json")?;
    let (specs, conflicts) = declared_sheets(&json)?;
    for sheet in &conflicts {
        log(&format!("split: {sheet} is declared with two grids; left out"));
    }
    remove_tree(out)?;
    fs::create_dir_all(out).with_context(|| format!("create {}", out.display()))?;
    let sources: Vec<(SheetSpec, PathBuf, u64)> = specs
        .into_iter()
        .filter_map(|spec| {
            let path = spec.source(content);
            let size = fs::metadata(&path).ok().filter(|m| m.is_file())?.len();
            Some((spec, path, size))
        })
        .collect();
    if let Some(p) = progress {
        p.reset(sources.iter().map(|s| s.2).sum(), sources.len() as u64);
    }
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<SplitSheet>> = Mutex::new(Vec::new());
    let failed: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let cancelled = || progress.is_some_and(|p| p.cancelled());
    std::thread::scope(|scope| {
        for _ in 0..threads.clamp(1, 16) {
            scope.spawn(|| loop {
                if cancelled() {
                    return;
                }
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some((spec, path, size)) = sources.get(i) else {
                    return;
                };
                let dir = out.join(&spec.category).join(&spec.id);
                match split_one(path, spec, &dir) {
                    Ok(Some(sheet)) => done.lock().unwrap().push(sheet),
                    Ok(None) => {}
                    Err(e) => {
                        let _ = remove_tree(&dir);
                        let line = format!("{}/{}: {e:#}", spec.category, spec.id);
                        log(&format!("split: {line}; the client crops this sheet instead"));
                        failed.lock().unwrap().push(line);
                    }
                }
                if let Some(p) = progress {
                    p.add_bytes(*size);
                    p.blobs_done.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    });
    if cancelled() {
        return Err(fail(Kind::Cancelled, "image optimisation cancelled"));
    }
    let mut sheets = done.into_inner().unwrap_or_else(|p| p.into_inner());
    sheets.sort_by(|a, b| (&a.category, &a.id).cmp(&(&b.category, &b.id)));
    write_index(out, &sheets)?;
    let mut failed = failed.into_inner().unwrap_or_else(|p| p.into_inner());
    failed.sort();
    Ok(SplitReport {
        sheets_declared: sources.len(),
        sheets_split: sheets.len(),
        files_written: sheets.iter().map(|s| s.files).sum(),
        bytes_written: sheets.iter().map(|s| s.bytes).sum(),
        failed,
    })
}

/// `index.txt`, written to a temporary name and renamed into place.
fn write_index(out: &Path, sheets: &[SplitSheet]) -> Result<()> {
    let mut text = String::from(INDEX_HEADER);
    text.push('\n');
    for sheet in sheets {
        text.push_str(&sheet.index_line());
        text.push('\n');
    }
    let tmp = out.join(format!("{INDEX_FILE}.tmp"));
    fs::write(&tmp, text).with_context(|| format!("write {}", tmp.display()))?;
    fs::rename(&tmp, out.join(INDEX_FILE)).context("rename split index")?;
    Ok(())
}

/// How the frames of one sheet are written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pixels {
    /// 8-bit palette indices (any source bit depth, unpacked).
    Indexed { depth: u8 },
    Rgba,
    GrayAlpha,
}

impl Pixels {
    fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Indexed { .. } => 1,
            Self::Rgba => 4,
            Self::GrayAlpha => 2,
        }
    }
}

/// Split one sheet into `dir`; `None` when it is within the client limits.
fn split_one(source: &Path, spec: &SheetSpec, dir: &Path) -> Result<Option<SplitSheet>> {
    let bytes = fs::read(source).with_context(|| format!("read {}", source.display()))?;
    let mut probe = png::Decoder::new(Cursor::new(&bytes[..]));
    let header = probe.read_header_info().map_err(|e| anyhow!("PNG header: {e}"))?;
    let (width, height) = (header.width, header.height);
    if !oversized(width, height) {
        return Ok(None);
    }
    let indexed = header.color_type == ColorType::Indexed;
    let mut decoder = png::Decoder::new(Cursor::new(&bytes[..]));
    // Same transforms as the client's scanline decoder, except that indexed
    // sheets keep their indices (the palette is copied instead).
    decoder.set_transformations(if indexed {
        Transformations::IDENTITY
    } else {
        Transformations::ALPHA | Transformations::STRIP_16
    });
    let mut reader = decoder.read_info().map_err(|e| anyhow!("PNG: {e}"))?;
    if reader.info().interlaced {
        bail!("interlaced PNG");
    }
    let pixels = match reader.output_color_type() {
        (ColorType::Indexed, depth) if indexed => Pixels::Indexed { depth: depth as u8 },
        (ColorType::Rgba, BitDepth::Eight) => Pixels::Rgba,
        (ColorType::GrayscaleAlpha, BitDepth::Eight) => Pixels::GrayAlpha,
        other => bail!("unsupported PNG output format {other:?}"),
    };
    let palette = reader.info().palette.as_ref().map(|p| p.to_vec());
    let trns = reader.info().trns.as_ref().map(|t| t.to_vec());
    if indexed && palette.is_none() {
        bail!("indexed PNG without a palette");
    }
    // The grid rule of crop.rs::frame_rect. Only evenly divided grids are
    // split; any other sheet keeps the client's logical-size fallback.
    let (columns, rows) = (spec.columns, spec.rows);
    if columns == 0 || rows == 0 || width % columns != 0 || height % rows != 0 {
        bail!("{width}x{height} is not a {columns}x{rows} grid");
    }
    let (cell_w, cell_h) = (width / columns, height / rows);
    if cell_w == 0 || cell_h == 0 || cell_w > MAX_CELL_SIDE || cell_h > MAX_CELL_SIDE {
        bail!("frame cell {cell_w}x{cell_h} out of range");
    }
    if u64::from(cell_w) * u64::from(cell_h) * 4 > MAX_FRAME_BYTES {
        bail!("frame cell {cell_w}x{cell_h} too large");
    }
    fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    let bpp = pixels.bytes_per_pixel();
    let row_bytes = width as usize * bpp;
    let cell_row_bytes = cell_w as usize * bpp;
    let mut band = vec![0_u8; row_bytes * cell_h as usize];
    let mut frame = vec![0_u8; cell_row_bytes * cell_h as usize];
    let mut files = 0_u64;
    let mut written = 0_u64;
    for direction in 0..rows {
        for y in 0..cell_h as usize {
            let row = reader
                .next_row()
                .map_err(|e| anyhow!("PNG row: {e}"))?
                .ok_or_else(|| anyhow!("PNG ended before row {}", direction * cell_h + y as u32))?;
            let target = &mut band[y * row_bytes..(y + 1) * row_bytes];
            match pixels {
                Pixels::Indexed { depth } => unpack_indices(row.data(), depth, target)?,
                _ => {
                    let source = row.data().get(..row_bytes).ok_or_else(|| anyhow!("PNG row too short"))?;
                    target.copy_from_slice(source);
                }
            }
        }
        for column in 0..columns {
            let left = column as usize * cell_row_bytes;
            for y in 0..cell_h as usize {
                let start = y * row_bytes + left;
                frame[y * cell_row_bytes..(y + 1) * cell_row_bytes]
                    .copy_from_slice(&band[start..start + cell_row_bytes]);
            }
            let path = dir.join(format!("{direction}_{column}.png"));
            written += write_frame(&path, pixels, cell_w, cell_h, &frame, palette.as_deref(), trns.as_deref())?;
            files += 1;
        }
    }
    Ok(Some(SplitSheet {
        category: spec.category.clone(),
        id: spec.id.clone(),
        columns,
        rows,
        cell_width: cell_w,
        cell_height: cell_h,
        files,
        bytes: written,
    }))
}

/// Packed `depth`-bit palette indices (MSB first) to one byte each.
fn unpack_indices(row: &[u8], depth: u8, out: &mut [u8]) -> Result<()> {
    if depth == 8 {
        let source = row.get(..out.len()).ok_or_else(|| anyhow!("PNG row too short"))?;
        out.copy_from_slice(source);
        return Ok(());
    }
    let depth = usize::from(depth);
    if !matches!(depth, 1 | 2 | 4) || row.len() * 8 < out.len() * depth {
        bail!("bad indexed row (depth {depth})");
    }
    let per_byte = 8 / depth;
    let mask = (1_u8 << depth) - 1;
    for (x, target) in out.iter_mut().enumerate() {
        let byte = row[x / per_byte];
        let shift = 8 - depth * (x % per_byte + 1);
        *target = (byte >> shift) & mask;
    }
    Ok(())
}

/// Write one frame PNG; returns its size in bytes.
fn write_frame(
    path: &Path,
    pixels: Pixels,
    width: u32,
    height: u32,
    data: &[u8],
    palette: Option<&[u8]>,
    trns: Option<&[u8]>,
) -> Result<u64> {
    let file = fs::File::create(path).with_context(|| format!("create {}", path.display()))?;
    let mut sink = BufWriter::new(file);
    {
        let mut encoder = png::Encoder::new(&mut sink, width, height);
        encoder.set_depth(BitDepth::Eight);
        encoder.set_compression(png::Compression::Balanced);
        match pixels {
            Pixels::Indexed { .. } => {
                encoder.set_color(ColorType::Indexed);
                encoder.set_palette(palette.unwrap_or_default().to_vec());
                if let Some(trns) = trns {
                    encoder.set_trns(trns.to_vec());
                }
                // Filters rarely help palette images (PNG spec §12.8).
                encoder.set_filter(png::Filter::NoFilter);
            }
            Pixels::Rgba => encoder.set_color(ColorType::Rgba),
            Pixels::GrayAlpha => encoder.set_color(ColorType::GrayscaleAlpha),
        }
        let mut writer = encoder.write_header().map_err(|e| anyhow!("PNG encode: {e}"))?;
        writer.write_image_data(data).map_err(|e| anyhow!("PNG encode: {e}"))?;
        writer.finish().map_err(|e| anyhow!("PNG encode: {e}"))?;
    }
    sink.flush()?;
    Ok(fs::metadata(path)?.len())
}

/// The split index of an installed or staged version tree.
pub fn index_path(version_dir: &Path) -> PathBuf {
    version_dir.join(CONTENT_SUBDIR).join(SPLIT_DIR).join(INDEX_FILE)
}

/// Whether `version_dir` declares actor sheets (a game content tree).
pub fn has_sprites(version_dir: &Path) -> bool {
    version_dir.join(CONTENT_SUBDIR).join(SPRITES_JSON).is_file()
}

/// The install/repair step: split the oversized sheets of `version_dir`.
/// Never fails the caller except on cancel; every other problem is logged
/// and the client keeps cropping the sheets.
pub fn optimize_version(
    version_dir: &Path,
    threads: usize,
    progress: &Progress,
    log: &(dyn Fn(&str) + Sync),
) -> Result<()> {
    if !has_sprites(version_dir) {
        return Ok(());
    }
    progress.set_phase(Phase::Optimizing);
    let content = version_dir.join(CONTENT_SUBDIR);
    let out = content.join(SPLIT_DIR);
    // Never fill the disk the commit (installed.xst) still has to write.
    if let Some(free) = free_space(version_dir) {
        if free < MIN_FREE_BYTES {
            log(&format!("split: skipped, only {free} bytes free"));
            return Ok(());
        }
    }
    let started = Instant::now();
    match split_sheets(&content, &out, threads, Some(progress), log) {
        Ok(report) => {
            log(&format!(
                "split: {} of {} sheets into {} files / {} bytes in {:.1} s ({} failed)",
                report.sheets_split,
                report.sheets_declared,
                report.files_written,
                report.bytes_written,
                started.elapsed().as_secs_f64(),
                report.failed.len()
            ));
            Ok(())
        }
        Err(e) if kind_of(&e) == Kind::Cancelled => Err(e),
        Err(e) => {
            log(&format!("split: skipped ({e:#}); the client crops the sheets instead"));
            Ok(())
        }
    }
}

#[cfg(test)]
#[path = "split_tests.rs"]
mod tests;
