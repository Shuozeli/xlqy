//! The desktop launcher's install-time map image packs
//! (`launcher/crates/xlqy-launcher-core/src/xsf/maps.rs` has the format).
//!
//! Ground tiles and map objects are stored pre-decoded, one pack per image
//! directory, listed in `xsm/index.txt`. Each image in a pack is a one-cell
//! sprite pack (`xsf`), so it decodes with zstd only, to exactly the RGBA of
//! the client's own PNG decode. [`ImageDecoder`] decodes one image in
//! bounded steps, so even a 640 x 480 object never takes a whole frame. Any
//! miss or invalid file leaves the request to the PNG path.

// Only the browser/Electron reader (and tests) read map packs.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::collections::HashSet;
use std::io::{Cursor, Read};

use super::frames::raw;
use super::xsf::{SheetIndex, XsfError};

/// `assets/`-relative path of the list of map packs.
pub const LIST_RELATIVE: &str = "xsm/index.txt";
/// The only list format this client reads.
const LIST_HEADER: &str = "xlqy-xsm 1";
const PACK_MAGIC: &[u8; 4] = b"XMP1";
const FRAME_MAGIC: &[u8; 4] = b"XSF1";
const KIND_INDEXED: u8 = 1;

/// The `assets/`-relative image directories that have a pack.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct XsmList {
    keys: HashSet<String>,
}

fn safe(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains(['\\', '%', '?', '#', ':'])
        && path.split('/').all(|s| !s.is_empty() && s != "." && s != "..")
}

impl XsmList {
    /// `None` for another format version; unusable lines are skipped.
    pub fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()?.trim() != LIST_HEADER {
            return None;
        }
        let keys = lines.map(str::trim).filter(|line| safe(line)).map(str::to_owned).collect();
        Some(Self { keys })
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// The pack (`assets/`-relative) and entry name of a PNG, when its
    /// directory has a pack.
    pub fn locate<'a>(&self, image: &'a str) -> Option<(String, &'a str)> {
        if !safe(image) || !image.ends_with(".png") {
            return None;
        }
        let (dir, name) = image.rsplit_once('/')?;
        self.keys.contains(dir).then(|| (format!("xsm/{dir}.xmp"), name))
    }
}

/// One parsed `.xmp` table: image name -> (offset, len) in the images.
#[derive(Debug, PartialEq, Eq)]
pub struct MapPack {
    /// Sorted by name (the launcher writes them so; checked).
    entries: Vec<(String, u32, u32)>,
    images_start: usize,
}

impl MapPack {
    pub fn parse(bytes: &[u8]) -> Result<Self, XsfError> {
        if bytes.get(..4) != Some(PACK_MAGIC) {
            return Err(XsfError::Header);
        }
        let u32_at = |at: usize| -> Result<u32, XsfError> {
            Ok(u32::from_le_bytes(bytes.get(at..at + 4).ok_or(XsfError::Header)?.try_into().unwrap()))
        };
        let count = u32_at(4)? as usize;
        let mut at = 8;
        let mut entries = Vec::with_capacity(count.min(bytes.len() / 10));
        for _ in 0..count {
            let len = usize::from(u16::from_le_bytes(
                bytes.get(at..at + 2).ok_or(XsfError::Header)?.try_into().unwrap(),
            ));
            let name = bytes.get(at + 2..at + 2 + len).ok_or(XsfError::Header)?;
            let name = std::str::from_utf8(name).map_err(|_| XsfError::Header)?.to_owned();
            at += 2 + len;
            entries.push((name, u32_at(at)?, u32_at(at + 4)?));
            at += 8;
        }
        let images = bytes.len() - at.min(bytes.len());
        let sorted = entries.windows(2).all(|pair| pair[0].0 < pair[1].0);
        let inside = entries.iter().all(|(_, offset, len)| *offset as usize + *len as usize <= images);
        if !sorted || !inside {
            return Err(XsfError::Header);
        }
        Ok(Self { entries, images_start: at })
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// The bytes of image `name` in this pack's file `pack_bytes`.
    pub fn image<'a>(&self, pack_bytes: &'a [u8], name: &str) -> Option<&'a [u8]> {
        let index = self.entries.binary_search_by(|entry| entry.0.as_str().cmp(name)).ok()?;
        let (_, offset, len) = &self.entries[index];
        let start = self.images_start.checked_add(*offset as usize)?;
        pack_bytes.get(start..start.checked_add(*len as usize)?)
    }
}

/// Decodes one pack image into a raw frame (`frames::raw`) in steps of
/// about `step` output bytes: background fill, then the zstd box row by row.
pub struct ImageDecoder {
    index: SheetIndex,
    out: Vec<u8>,
    width: usize,
    /// The box: left, top, width (pixels), height, bytes per pixel.
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    bpp: usize,
    zstd: Option<ruzstd::decoding::StreamingDecoder<Cursor<Vec<u8>>, ruzstd::decoding::FrameDecoder>>,
    row: Vec<u8>,
    filled: usize,
    y: usize,
}

impl ImageDecoder {
    /// Parse `image` (a one-cell sprite pack without references) and fill
    /// the frame with its background.
    pub fn new(image: &[u8]) -> Result<Self, XsfError> {
        let index = SheetIndex::parse(image)?;
        if (index.columns(), index.rows()) != (1, 1) {
            return Err(XsfError::Geometry);
        }
        let (Some((None, frame)), (width, height)) = (index.frame(0, 0), index.size()) else {
            return Err(XsfError::Header);
        };
        let file = index.blob(image, frame).ok_or(XsfError::Header)?;
        if file.get(..4) != Some(FRAME_MAGIC) || file.get(5) != Some(&0) {
            return Err(XsfError::Header);
        }
        let kind = *file.get(4).ok_or(XsfError::Header)?;
        let field = |at: usize| -> Result<usize, XsfError> {
            Ok(usize::from(u16::from_le_bytes(file.get(at..at + 2).ok_or(XsfError::Header)?.try_into().unwrap())))
        };
        let (x0, y0, w, h) = (field(6)?, field(8)?, field(10)?, field(12)?);
        if x0 + w > width as usize || y0 + h > height as usize {
            return Err(XsfError::Geometry);
        }
        let bpp = if kind == KIND_INDEXED { 1 } else { 4 };
        let background = file.get(14..14 + bpp).ok_or(XsfError::Header)?;
        let bg = index.pixel(background).ok_or(XsfError::Kind)?;
        let at = 14 + bpp;
        let raw_len = u32::from_le_bytes(file.get(at..at + 4).ok_or(XsfError::Header)?.try_into().unwrap()) as usize;
        if raw_len != w * h * bpp {
            return Err(XsfError::Geometry);
        }
        let mut out = raw::blank(width, height).ok_or(XsfError::Geometry)?;
        if bg != [0; 4] {
            for pixel in raw::pixels_mut(&mut out).chunks_exact_mut(4) {
                pixel.copy_from_slice(&bg);
            }
        }
        let zstd = if raw_len == 0 {
            None
        } else {
            let payload = file[at + 4..].to_vec();
            Some(ruzstd::decoding::StreamingDecoder::new(Cursor::new(payload)).map_err(|_| XsfError::Payload)?)
        };
        Ok(Self {
            index,
            out,
            width: width as usize,
            x0,
            y0,
            w,
            h,
            bpp,
            zstd,
            row: vec![0; w * bpp],
            filled: 0,
            y: 0,
        })
    }

    /// Decode about `step` more bytes of the box; `true` once complete.
    pub fn step(&mut self, step: usize) -> Result<bool, XsfError> {
        let Some(zstd) = self.zstd.as_mut() else {
            return Ok(true);
        };
        let mut budget = step.max(1);
        while self.y < self.h && budget > 0 {
            let want = (self.row.len() - self.filled).min(budget);
            let read = zstd.read(&mut self.row[self.filled..self.filled + want]).map_err(|_| XsfError::Payload)?;
            if read == 0 {
                return Err(XsfError::Payload);
            }
            self.filled += read;
            budget = budget.saturating_sub(read);
            if self.filled < self.row.len() {
                continue;
            }
            let start = ((self.y0 + self.y) * self.width + self.x0) * 4;
            let target = &mut raw::pixels_mut(&mut self.out)[start..start + self.w * 4];
            if self.bpp == 4 {
                target.copy_from_slice(&self.row);
            } else {
                for (pixel, &index) in target.chunks_exact_mut(4).zip(&self.row) {
                    pixel.copy_from_slice(&self.index.palette_entry(index));
                }
            }
            self.filled = 0;
            self.y += 1;
        }
        if self.y < self.h {
            return Ok(false);
        }
        // The box must end exactly where the zstd frame does.
        if zstd.read(&mut [0_u8; 1]).map_err(|_| XsfError::Payload)? != 0 {
            return Err(XsfError::Payload);
        }
        self.zstd = None;
        Ok(true)
    }

    /// The finished raw frame (`frames::raw`); call after `step` is `true`.
    pub fn finish(self) -> Option<Vec<u8>> {
        self.zstd.is_none().then_some(self.out)
    }

    /// Decode all at once.
    #[cfg(test)]
    pub fn decode(image: &[u8]) -> Result<Vec<u8>, XsfError> {
        let mut decoder = Self::new(image)?;
        while !decoder.step(usize::MAX)? {}
        decoder.finish().ok_or(XsfError::Payload)
    }
}

#[cfg(all(test, not(feature = "godot_host")))]
mod tests;
#[cfg(all(test, not(feature = "godot_host")))]
mod real_art_tests;
