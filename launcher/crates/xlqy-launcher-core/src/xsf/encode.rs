//! One sheet to an `.xsp` sheet pack (format in `mod.rs`). Rows are decoded
//! one cell band at a time, so even a 6400 x 3840 mount sheet needs only one
//! band of pixels in memory. Frames are stored once across all sheets: the
//! first sheet that produces a frame keeps it, later ones point at it.

use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use anyhow::{anyhow, bail, Context, Result};
use png::{BitDepth, ColorType, Transformations};
use sha2::{Digest, Sha256};

use super::sheets::Grid;
use super::{FRAME_MAGIC, KIND_INDEXED, KIND_RGBA, PACK_MAGIC, ZSTD_LEVEL};

/// The client's limits (`frames/mod.rs` MAX_LOGICAL_SIDE, `crop.rs`).
const MAX_CELL_SIDE: u32 = 4096;
const MAX_CELL_BYTES: u64 = 64 * 1024 * 1024;

/// Where a frame's bytes live: in the blob area of sheet `sheet`'s pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loc {
    pub sheet: usize,
    pub offset: u32,
    pub len: u32,
}

/// Every distinct frame (by the first 16 bytes of the SHA-256 of its frame
/// bytes) and the pack that holds it, shared by all workers.
#[derive(Default)]
pub struct FrameTable {
    frames: Mutex<HashMap<[u8; 16], Loc>>,
    pub unique: AtomicU64,
    pub bytes: AtomicU64,
}

impl FrameTable {
    /// The frame's location; a frame not seen before is appended to `blobs`
    /// (the pack of sheet `sheet` being built).
    fn place(&self, sheet: usize, file: &[u8], blobs: &mut Vec<u8>) -> Result<Loc> {
        let digest = Sha256::digest(file);
        let mut id = [0_u8; 16];
        id.copy_from_slice(&digest[..16]);
        let mut frames = self.frames.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(loc) = frames.get(&id) {
            return Ok(*loc);
        }
        let loc = Loc {
            sheet,
            offset: u32::try_from(blobs.len()).map_err(|_| anyhow!("pack over 4 GiB"))?,
            len: u32::try_from(file.len()).map_err(|_| anyhow!("frame over 4 GiB"))?,
        };
        frames.insert(id, loc);
        drop(frames);
        blobs.extend_from_slice(file);
        self.unique.fetch_add(1, Ordering::Relaxed);
        self.bytes.fetch_add(file.len() as u64, Ordering::Relaxed);
        Ok(loc)
    }
}

/// What one converted sheet produced.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Converted {
    pub frames: u64,
    pub pack_bytes: u64,
    /// Other sheets (`sources` indexes) whose packs hold some of its frames.
    pub refs: Vec<usize>,
}

/// Decoded pixel source of one sheet.
enum Source {
    /// Palette indices, one byte each, and the palette as png's ALPHA
    /// transform expands it.
    Indexed { depth: u8, palette: Vec<[u8; 4]> },
    /// The client's decode output: RGBA8, or gray+alpha8 expanded to RGBA.
    Rgba { gray_alpha: bool },
}

/// Convert the PNG `bytes` with `grid` into the pack `xsp` of sheet number
/// `sheet`; `path_of` names a sheet number's `assets/`-relative PNG path (for
/// references to other packs). `cancelled` is polled once per cell band.
#[allow(clippy::too_many_arguments)]
pub fn convert_sheet(
    bytes: &[u8],
    grid: Grid,
    sheet: usize,
    path_of: &dyn Fn(usize) -> String,
    xsp: &Path,
    table: &FrameTable,
    compressor: &mut zstd::bulk::Compressor<'_>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Option<Converted>> {
    let Some((pack, converted)) = sheet_pack(bytes, grid, sheet, path_of, table, compressor, cancelled)? else {
        return Ok(None);
    };
    if let Some(parent) = xsp.parent() {
        fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    fs::write(xsp, &pack).with_context(|| format!("write {}", xsp.display()))?;
    Ok(Some(converted))
}

/// The `.xsp` bytes of the PNG `bytes` cut by `grid` (see `convert_sheet`).
#[allow(clippy::too_many_arguments)]
pub(super) fn sheet_pack(
    bytes: &[u8],
    grid: Grid,
    sheet: usize,
    path_of: &dyn Fn(usize) -> String,
    table: &FrameTable,
    compressor: &mut zstd::bulk::Compressor<'_>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Option<(Vec<u8>, Converted)>> {
    let mut probe = png::Decoder::new(Cursor::new(bytes));
    let header = probe.read_header_info().map_err(|e| anyhow!("PNG header: {e}"))?;
    let (width, height) = (header.width, header.height);
    let indexed = header.color_type == ColorType::Indexed;
    let Some((cell_w, cell_h, columns, rows)) = grid.cells(width, height) else {
        bail!("{width}x{height} is not an even {grid:?} grid");
    };
    if cell_w > MAX_CELL_SIDE || cell_h > MAX_CELL_SIDE || u64::from(cell_w) * u64::from(cell_h) * 4 > MAX_CELL_BYTES {
        bail!("frame cell {cell_w}x{cell_h} out of range");
    }
    let columns16 = u16::try_from(columns).map_err(|_| anyhow!("{columns} columns"))?;
    let rows16 = u16::try_from(rows).map_err(|_| anyhow!("{rows} rows"))?;
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(if indexed {
        Transformations::IDENTITY
    } else {
        Transformations::ALPHA | Transformations::STRIP_16
    });
    let mut reader = decoder.read_info().map_err(|e| anyhow!("PNG: {e}"))?;
    if reader.info().interlaced {
        bail!("interlaced PNG");
    }
    let source = match reader.output_color_type() {
        (ColorType::Indexed, depth) if indexed => Source::Indexed {
            depth: depth as u8,
            palette: rgba_palette(reader.info())?,
        },
        (ColorType::Rgba, BitDepth::Eight) if !indexed => Source::Rgba { gray_alpha: false },
        (ColorType::GrayscaleAlpha, BitDepth::Eight) if !indexed => Source::Rgba { gray_alpha: true },
        other => bail!("unsupported PNG output format {other:?}"),
    };
    let (kind, bpp) = match source {
        Source::Indexed { .. } => (KIND_INDEXED, 1_usize),
        Source::Rgba { .. } => (KIND_RGBA, 4_usize),
    };
    let row_bytes = width as usize * bpp;
    let cell_row = cell_w as usize * bpp;
    let mut band = vec![0_u8; row_bytes * cell_h as usize];
    let mut cell = vec![0_u8; cell_row * cell_h as usize];
    let mut cells = Vec::with_capacity(columns as usize * rows as usize);
    let mut blobs = Vec::new();
    for direction in 0..rows {
        if cancelled() {
            return Ok(None);
        }
        for y in 0..cell_h as usize {
            let row = reader
                .next_row()
                .map_err(|e| anyhow!("PNG row: {e}"))?
                .ok_or_else(|| anyhow!("PNG ended before row {}", direction * cell_h + y as u32))?;
            let target = &mut band[y * row_bytes..(y + 1) * row_bytes];
            match &source {
                Source::Indexed { depth, .. } => unpack_indices(row.data(), *depth, target)?,
                Source::Rgba { gray_alpha: false } => {
                    target.copy_from_slice(row.data().get(..row_bytes).ok_or_else(|| anyhow!("PNG row too short"))?);
                }
                Source::Rgba { gray_alpha: true } => {
                    let data = row.data().get(..width as usize * 2).ok_or_else(|| anyhow!("PNG row too short"))?;
                    for (pixel, out) in data.chunks_exact(2).zip(target.chunks_exact_mut(4)) {
                        out.copy_from_slice(&[pixel[0], pixel[0], pixel[0], pixel[1]]);
                    }
                }
            }
        }
        for column in 0..columns as usize {
            for y in 0..cell_h as usize {
                let start = y * row_bytes + column * cell_row;
                cell[y * cell_row..(y + 1) * cell_row].copy_from_slice(&band[start..start + cell_row]);
            }
            let file = match &source {
                Source::Indexed { palette, .. } => encode_indexed(&cell, cell_w, cell_h, palette, compressor)?,
                Source::Rgba { .. } => encode_rgba(&cell, cell_w, cell_h, compressor)?,
            };
            cells.push(table.place(sheet, &file, &mut blobs)?);
        }
    }
    let palette: &[[u8; 4]] = match &source {
        Source::Indexed { palette, .. } => palette,
        Source::Rgba { .. } => &[],
    };
    let mut refs: Vec<usize> = Vec::new();
    for loc in &cells {
        if loc.sheet != sheet && !refs.contains(&loc.sheet) {
            refs.push(loc.sheet);
        }
    }
    let ref_count = u16::try_from(refs.len()).map_err(|_| anyhow!("{} referenced packs", refs.len()))?;
    let mut pack = Vec::with_capacity(64 + palette.len() * 4 + cells.len() * 10 + blobs.len());
    pack.extend_from_slice(PACK_MAGIC);
    for v in [cell_w as u16, cell_h as u16, columns16, rows16] {
        pack.extend_from_slice(&v.to_le_bytes());
    }
    pack.push(kind);
    pack.extend_from_slice(&(palette.len() as u16).to_le_bytes());
    for entry in palette {
        pack.extend_from_slice(entry);
    }
    pack.extend_from_slice(&ref_count.to_le_bytes());
    for &other in &refs {
        let path = path_of(other);
        pack.extend_from_slice(&u16::try_from(path.len()).map_err(|_| anyhow!("long path"))?.to_le_bytes());
        pack.extend_from_slice(path.as_bytes());
    }
    for loc in &cells {
        let which = if loc.sheet == sheet { 0 } else { 1 + refs.iter().position(|&r| r == loc.sheet).unwrap_or(0) as u16 };
        pack.extend_from_slice(&which.to_le_bytes());
        pack.extend_from_slice(&loc.offset.to_le_bytes());
        pack.extend_from_slice(&loc.len.to_le_bytes());
    }
    pack.extend_from_slice(&blobs);
    let converted = Converted {
        frames: cells.len() as u64,
        pack_bytes: pack.len() as u64,
        refs,
    };
    Ok(Some((pack, converted)))
}

/// PLTE + tRNS as png 0.18's ALPHA transform expands them
/// (`decoder/transform/palette.rs::create_rgba_palette`): a tRNS longer than
/// the palette is ignored, entries past tRNS are opaque. Indices past the
/// palette decode to opaque black, which the client reproduces.
fn rgba_palette(info: &png::Info<'_>) -> Result<Vec<[u8; 4]>> {
    let plte = info.palette.as_deref().ok_or_else(|| anyhow!("indexed PNG without a palette"))?;
    let entries = (plte.len() / 3).min(256);
    let trns = info.trns.as_deref().unwrap_or(&[]);
    let trns = if trns.len() <= entries { trns } else { &[] };
    Ok((0..entries)
        .map(|i| [plte[3 * i], plte[3 * i + 1], plte[3 * i + 2], trns.get(i).copied().unwrap_or(255)])
        .collect())
}

/// Packed `depth`-bit palette indices (MSB first) to one byte each.
pub(super) fn unpack_indices(row: &[u8], depth: u8, out: &mut [u8]) -> Result<()> {
    if depth == 8 {
        out.copy_from_slice(row.get(..out.len()).ok_or_else(|| anyhow!("PNG row too short"))?);
        return Ok(());
    }
    let depth = usize::from(depth);
    if !matches!(depth, 1 | 2 | 4) || row.len() * 8 < out.len() * depth {
        bail!("bad indexed row (depth {depth})");
    }
    let per_byte = 8 / depth;
    let mask = (1_u8 << depth) - 1;
    for (x, target) in out.iter_mut().enumerate() {
        let shift = 8 - depth * (x % per_byte + 1);
        *target = (row[x / per_byte] >> shift) & mask;
    }
    Ok(())
}

/// `(x0, y0, w, h)` of the pixels that differ from `bg` (`bpp`-byte
/// pixels); all zero when none.
fn bounding_box(cell: &[u8], cell_w: u32, cell_h: u32, bg: &[u8]) -> (u32, u32, u32, u32) {
    let bpp = bg.len();
    let row_bytes = cell_w as usize * bpp;
    let (mut x0, mut y0, mut x1, mut y1) = (cell_w as usize, cell_h, 0_usize, 0);
    for (y, row) in cell.chunks_exact(row_bytes).enumerate() {
        let differs = |pixel: &[u8]| pixel != bg;
        let first = if bpp == 1 {
            row.iter().position(|&b| b != bg[0])
        } else {
            row.chunks_exact(bpp).position(differs)
        };
        let Some(first) = first else { continue };
        let last = if bpp == 1 {
            row.iter().rposition(|&b| b != bg[0]).unwrap_or(first)
        } else {
            row.chunks_exact(bpp).rposition(differs).unwrap_or(first)
        };
        x0 = x0.min(first);
        x1 = x1.max(last + 1);
        y0 = y0.min(y as u32);
        y1 = y as u32 + 1;
    }
    if x1 == 0 {
        return (0, 0, 0, 0);
    }
    (x0 as u32, y0, (x1 - x0) as u32, y1 - y0)
}

fn encode_indexed(
    cell: &[u8],
    cell_w: u32,
    cell_h: u32,
    palette: &[[u8; 4]],
    compressor: &mut zstd::bulk::Compressor<'_>,
) -> Result<Vec<u8>> {
    let alpha = |i: usize| palette.get(i).map_or(255, |c| c[3]);
    // Usual case: the palette has one transparent entry, so if it occurs it
    // is the most common transparent index; no histogram needed.
    let mut transparent = (0..palette.len()).filter(|&i| alpha(i) == 0);
    if let (Some(only), None) = (transparent.next(), transparent.next()) {
        let only = only as u8;
        if cell.contains(&only) {
            return encode_box(KIND_INDEXED, cell, cell_w, cell_h, &[only], compressor);
        }
    }
    let mut counts = [0_u32; 256];
    for &index in cell {
        counts[usize::from(index)] += 1;
    }
    let most_common = |transparent_only: bool| {
        let mut best: Option<usize> = None;
        for i in 0..256 {
            if counts[i] > 0 && (!transparent_only || alpha(i) == 0) && best.is_none_or(|b| counts[i] > counts[b]) {
                best = Some(i);
            }
        }
        best
    };
    let bg = most_common(true).or_else(|| most_common(false)).unwrap_or(0) as u8;
    encode_box(KIND_INDEXED, cell, cell_w, cell_h, &[bg], compressor)
}

/// The frame file of `cell` (`bg.len()` bytes per pixel) around `bg`.
fn encode_box(
    kind: u8,
    cell: &[u8],
    cell_w: u32,
    cell_h: u32,
    bg: &[u8],
    compressor: &mut zstd::bulk::Compressor<'_>,
) -> Result<Vec<u8>> {
    let bpp = bg.len();
    let (x0, y0, w, h) = bounding_box(cell, cell_w, cell_h, bg);
    let mut boxed = Vec::with_capacity(w as usize * h as usize * bpp);
    for y in y0..y0 + h {
        let start = (y * cell_w + x0) as usize * bpp;
        boxed.extend_from_slice(&cell[start..start + w as usize * bpp]);
    }
    frame_file(kind, (x0, y0, w, h), bg, &boxed, compressor)
}

fn encode_rgba(cell: &[u8], cell_w: u32, cell_h: u32, compressor: &mut zstd::bulk::Compressor<'_>) -> Result<Vec<u8>> {
    let pixel = |i: usize| -> [u8; 4] { cell[i * 4..i * 4 + 4].try_into().unwrap() };
    let pixels = cell_w as usize * cell_h as usize;
    // Most common fully transparent value; most common value otherwise.
    let mut counts: HashMap<[u8; 4], u32> = HashMap::new();
    for i in 0..pixels {
        let p = pixel(i);
        if p[3] == 0 {
            *counts.entry(p).or_default() += 1;
        }
    }
    if counts.is_empty() {
        for i in 0..pixels {
            *counts.entry(pixel(i)).or_default() += 1;
        }
    }
    let bg = counts
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
        .map_or([0; 4], |(value, _)| value);
    encode_box(KIND_RGBA, cell, cell_w, cell_h, &bg, compressor)
}

fn frame_file(
    kind: u8,
    (x0, y0, w, h): (u32, u32, u32, u32),
    bg: &[u8],
    boxed: &[u8],
    compressor: &mut zstd::bulk::Compressor<'_>,
) -> Result<Vec<u8>> {
    let payload = compressor.compress(boxed).context("zstd")?;
    let mut out = Vec::with_capacity(22 + payload.len());
    out.extend_from_slice(FRAME_MAGIC);
    out.push(kind);
    out.push(0); // flags
    for v in [x0, y0, w, h] {
        out.extend_from_slice(&(v as u16).to_le_bytes());
    }
    out.extend_from_slice(bg);
    out.extend_from_slice(&(boxed.len() as u32).to_le_bytes());
    out.extend_from_slice(&payload);
    Ok(out)
}

/// Level of the zstd payloads (`mod.rs`); a fresh compressor per worker.
pub fn compressor() -> Result<zstd::bulk::Compressor<'static>> {
    zstd::bulk::Compressor::new(ZSTD_LEVEL).context("zstd compressor")
}
