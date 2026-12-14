//! The desktop launcher's install-time "XSF" sprite conversion
//! (`launcher/crates/xlqy-launcher-core/src/xsf/mod.rs` has the format).
//!
//! Every declared grid sheet (actors, mounts, player effects) is also stored
//! as one pack of small zstd frames per sheet (`.xsp`), listed in
//! `xsf/index.txt`. A frame request whose sheet rectangles each lie in one
//! cell of a converted sheet reads those cells instead of decoding the PNG
//! sheet: the reader fetches the sheet's pack (and the one other pack it
//! may share frames with), decodes the cells here,
//! and renders through [`CellPackage`], whose [`PackageRead::decoded_cell`]
//! the sprite, mount and player crops check before the sheet paths. Any
//! miss or invalid file leaves the request to the PNG path. Cells decode to
//! exactly the RGBA of the client's PNG crop.

// Only the browser/Electron reader (and tests) read XSF files.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::collections::HashSet;

mod assembly;
mod cells;

pub use assembly::SheetAssembly;
pub use cells::{CellPackage, CellProbe};

/// `assets/`-relative path of the list of converted sheets.
pub const LIST_RELATIVE: &str = "xsf/index.txt";
/// The only list format this client reads.
const LIST_HEADER: &str = "xlqy-xsf 2";
const PACK_MAGIC: &[u8; 4] = b"XSP1";
const FRAME_MAGIC: &[u8; 4] = b"XSF1";
const KIND_INDEXED: u8 = 1;
const KIND_RGBA: u8 = 4;
/// `crop.rs` limits: cell side and decoded cell bytes.
const MAX_CELL_SIDE: u32 = 4096;
const MAX_CELL_BYTES: usize = 64 * 1024 * 1024;

/// The `assets/`-relative PNG paths of every converted sheet.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct XsfList {
    sheets: HashSet<String>,
}

impl XsfList {
    /// `None` for another format version; unusable lines are skipped.
    pub fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()?.trim() != LIST_HEADER {
            return None;
        }
        let sheets = lines
            .map(str::trim)
            .filter(|line| sheet_pack_relative(line).is_some())
            .map(str::to_owned)
            .collect();
        Some(Self { sheets })
    }

    pub fn len(&self) -> usize {
        self.sheets.len()
    }

    pub fn contains(&self, sheet: &str) -> bool {
        self.sheets.contains(sheet)
    }

}

/// `xsf/<sheet without .png>.xsp` for an `assets/`-relative PNG path.
pub fn sheet_pack_relative(sheet: &str) -> Option<String> {
    let stem = sheet.strip_suffix(".png")?;
    let safe = !stem.is_empty()
        && !sheet.starts_with('/')
        && !sheet.contains(['\\', '%', '?', '#', ':'])
        && sheet.split('/').all(|s| !s.is_empty() && s != "." && s != "..");
    safe.then(|| format!("xsf/{stem}.xsp"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XsfError {
    Header,
    Geometry,
    Kind,
    Payload,
}

/// Where a cell's frame is: in this pack (`pack` 0) or in the pack of
/// `refs[pack - 1]`, at `offset` from that pack's frame blobs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameRef {
    pub pack: u16,
    pub offset: u32,
    pub len: u32,
}

/// One parsed `.xsp` header: the grid, the palette, the packs it shares
/// frames with and where every cell's frame is. The frame bytes stay in the
/// stream's memory cache (`blob`).
#[derive(Debug, PartialEq, Eq)]
pub struct SheetIndex {
    cell_w: u32,
    cell_h: u32,
    columns: u32,
    rows: u32,
    kind: u8,
    /// Indexed sheets: the 256-entry expanded palette (past PLTE: opaque black).
    palette: Vec<[u8; 4]>,
    refs: Vec<String>,
    cells: Vec<FrameRef>,
    /// Offset of the frame blobs in the pack file.
    blob_start: usize,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?)))
}

impl SheetIndex {
    pub fn parse(bytes: &[u8]) -> Result<Self, XsfError> {
        if bytes.get(..4) != Some(PACK_MAGIC) {
            return Err(XsfError::Header);
        }
        let field = |at| u16_at(bytes, at).ok_or(XsfError::Header);
        let (cell_w, cell_h, columns, rows) = (field(4)?, field(6)?, field(8)?, field(10)?);
        let kind = *bytes.get(12).ok_or(XsfError::Header)?;
        let pal_len = field(13)? as usize;
        if cell_w == 0
            || cell_h == 0
            || columns == 0
            || rows == 0
            || cell_w > MAX_CELL_SIDE
            || cell_h > MAX_CELL_SIDE
            || cell_w as usize * cell_h as usize * 4 > MAX_CELL_BYTES
        {
            return Err(XsfError::Geometry);
        }
        let mut palette = Vec::new();
        match kind {
            KIND_INDEXED if pal_len <= 256 => {
                palette = vec![[0, 0, 0, 255]; 256];
                let entries = bytes.get(15..15 + 4 * pal_len).ok_or(XsfError::Header)?;
                for (slot, entry) in palette.iter_mut().zip(entries.chunks_exact(4)) {
                    slot.copy_from_slice(entry);
                }
            }
            KIND_RGBA if pal_len == 0 => {}
            _ => return Err(XsfError::Kind),
        }
        let mut at = 15 + 4 * pal_len;
        let ref_count = field(at)? as usize;
        at += 2;
        let mut refs = Vec::with_capacity(ref_count);
        for _ in 0..ref_count {
            let len = field(at)? as usize;
            let path = bytes.get(at + 2..at + 2 + len).ok_or(XsfError::Header)?;
            let path = std::str::from_utf8(path).map_err(|_| XsfError::Header)?;
            sheet_pack_relative(path).ok_or(XsfError::Header)?;
            refs.push(path.to_owned());
            at += 2 + len;
        }
        let count = columns as usize * rows as usize;
        let table = bytes.get(at..at + 10 * count).ok_or(XsfError::Header)?;
        let blob_start = at + 10 * count;
        let blobs = bytes.len() - blob_start;
        let mut cells = Vec::with_capacity(count);
        for entry in table.chunks_exact(10) {
            let cell = FrameRef {
                pack: u16::from_le_bytes([entry[0], entry[1]]),
                offset: u32::from_le_bytes(entry[2..6].try_into().unwrap()),
                len: u32::from_le_bytes(entry[6..10].try_into().unwrap()),
            };
            let end = cell.offset as usize + cell.len as usize;
            if usize::from(cell.pack) > refs.len() || (cell.pack == 0 && end > blobs) {
                return Err(XsfError::Header);
            }
            cells.push(cell);
        }
        Ok(Self {
            cell_w,
            cell_h,
            columns,
            rows,
            kind,
            palette,
            refs,
            cells,
            blob_start,
        })
    }

    /// The PNG sheet's size.
    pub fn size(&self) -> (u32, u32) {
        (self.cell_w * self.columns, self.cell_h * self.rows)
    }

    pub fn columns(&self) -> u32 {
        self.columns
    }

    pub fn rows(&self) -> u32 {
        self.rows
    }

    /// `(column, row)` of the one cell that holds the whole rectangle.
    pub fn cell_of(&self, x: u32, y: u32, width: u32, height: u32) -> Option<(u32, u32)> {
        if width == 0 || height == 0 {
            return None;
        }
        let (column, row) = (x / self.cell_w, y / self.cell_h);
        let inside = column < self.columns
            && row < self.rows
            && u64::from(x % self.cell_w) + u64::from(width) <= u64::from(self.cell_w)
            && u64::from(y % self.cell_h) + u64::from(height) <= u64::from(self.cell_h);
        inside.then_some((column, row))
    }

    /// Where cell (`column`, `row`)'s frame is, and the `assets/`-relative
    /// PNG path of the sheet whose pack holds it (`None`: this one).
    pub fn frame(&self, column: u32, row: u32) -> Option<(Option<&str>, FrameRef)> {
        if column >= self.columns || row >= self.rows {
            return None;
        }
        let cell = *self.cells.get((row * self.columns + column) as usize)?;
        let pack = match cell.pack {
            0 => None,
            k => Some(self.refs.get(usize::from(k) - 1)?.as_str()),
        };
        Some((pack, cell))
    }

    /// The sheets whose packs hold frames of this one (`frame`).
    pub fn shared_packs(&self) -> impl Iterator<Item = &str> {
        self.refs.iter().map(String::as_str)
    }

    /// The bytes of a frame in this pack's file `pack_bytes`.
    pub fn blob<'a>(&self, pack_bytes: &'a [u8], frame: FrameRef) -> Option<&'a [u8]> {
        let start = self.blob_start.checked_add(frame.offset as usize)?;
        pack_bytes.get(start..start.checked_add(frame.len as usize)?)
    }

    /// The RGBA of one stored pixel value: a palette index (indexed packs)
    /// or the RGBA itself; `None` for a value of the wrong size.
    pub fn pixel(&self, value: &[u8]) -> Option<[u8; 4]> {
        match (self.kind, value) {
            (KIND_INDEXED, [index]) => Some(self.palette[usize::from(*index)]),
            (KIND_RGBA, [r, g, b, a]) => Some([*r, *g, *b, *a]),
            _ => None,
        }
    }

    /// Palette entry `index` of an indexed pack (opaque black past PLTE).
    pub fn palette_entry(&self, index: u8) -> [u8; 4] {
        self.palette.get(usize::from(index)).copied().unwrap_or([0, 0, 0, 255])
    }

    /// A frame blob as the cell's full RGBA (`cell_w` x `cell_h`).
    pub fn decode_cell(&self, file: &[u8]) -> Result<Vec<u8>, XsfError> {
        if file.get(..4) != Some(FRAME_MAGIC) {
            return Err(XsfError::Header);
        }
        if file.get(4) != Some(&self.kind) || file.get(5) != Some(&0) {
            return Err(XsfError::Kind);
        }
        let field = |at| u16_at(file, at).ok_or(XsfError::Header);
        let (x0, y0, w, h) = (field(6)?, field(8)?, field(10)?, field(12)?);
        if x0 + w > self.cell_w || y0 + h > self.cell_h {
            return Err(XsfError::Geometry);
        }
        let bpp = if self.kind == KIND_INDEXED { 1 } else { 4 };
        let bg_bytes = file.get(14..14 + bpp).ok_or(XsfError::Header)?;
        let bg = match self.kind {
            KIND_INDEXED => self.palette[usize::from(bg_bytes[0])],
            _ => bg_bytes.try_into().map_err(|_| XsfError::Header)?,
        };
        let at = 14 + bpp;
        let raw_len = u32::from_le_bytes(
            file.get(at..at + 4)
                .ok_or(XsfError::Header)?
                .try_into()
                .map_err(|_| XsfError::Header)?,
        ) as usize;
        let (w, h, x0, y0) = (w as usize, h as usize, x0 as usize, y0 as usize);
        if raw_len != w * h * bpp {
            return Err(XsfError::Geometry);
        }
        let cell_w = self.cell_w as usize;
        let mut out = if bg == [0; 4] {
            vec![0_u8; cell_w * self.cell_h as usize * 4]
        } else {
            bg.repeat(cell_w * self.cell_h as usize)
        };
        if raw_len == 0 {
            return Ok(out);
        }
        let mut boxed = vec![0_u8; raw_len];
        let written = ruzstd::decoding::FrameDecoder::new()
            .decode_all(&file[at + 4..], &mut boxed)
            .map_err(|_| XsfError::Payload)?;
        if written != raw_len {
            return Err(XsfError::Payload);
        }
        for (y, source) in boxed.chunks_exact(w * bpp).enumerate() {
            let start = ((y0 + y) * cell_w + x0) * 4;
            let target = &mut out[start..start + w * 4];
            if bpp == 4 {
                target.copy_from_slice(source);
            } else {
                for (pixel, &index) in target.chunks_exact_mut(4).zip(source) {
                    pixel.copy_from_slice(&self.palette[usize::from(index)]);
                }
            }
        }
        Ok(out)
    }

    /// Copy a decoded cell (`decode_cell`) into the whole sheet's RGBA.
    pub fn blit_cell(&self, sheet_rgba: &mut [u8], column: u32, row: u32, cell: &[u8]) -> Option<()> {
        let (width, _) = self.size();
        let (cell_w, cell_h) = (self.cell_w as usize, self.cell_h as usize);
        let row_bytes = cell_w * 4;
        for y in 0..cell_h {
            let target = ((row as usize * cell_h + y) * width as usize + column as usize * cell_w) * 4;
            sheet_rgba
                .get_mut(target..target + row_bytes)?
                .copy_from_slice(cell.get(y * row_bytes..(y + 1) * row_bytes)?);
        }
        Some(())
    }

    /// Copy the `width` x `height` rectangle at (`x`, `y`) of the sheet out
    /// of its decoded cell `rgba`.
    pub(super) fn crop(&self, rgba: &[u8], x: u32, y: u32, width: u32, height: u32) -> Option<image::RgbaImage> {
        let (left, top) = ((x % self.cell_w) as usize, (y % self.cell_h) as usize);
        let stride = self.cell_w as usize * 4;
        let row_bytes = width as usize * 4;
        let mut out = Vec::with_capacity(row_bytes * height as usize);
        for row in top..top + height as usize {
            let start = row * stride + left * 4;
            out.extend_from_slice(rgba.get(start..start + row_bytes)?);
        }
        image::RgbaImage::from_raw(width, height, out)
    }
}

#[cfg(all(test, not(feature = "godot_host")))]
mod tests;
#[cfg(all(test, not(feature = "godot_host")))]
mod real_art_tests;
