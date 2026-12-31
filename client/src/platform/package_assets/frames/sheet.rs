//! Fully decoded RGBA package sheets and frame crops from them.
//!
//! A generated frame used to decode its sheet's PNG rows again for every
//! frame request and then re-encode the composed frame as a PNG that Bevy
//! decoded a second time. A decoded sheet is cached once (bounded by
//! `SheetCache`) and every frame of it is a memory copy. `SheetDecoder`
//! decodes in row steps so a caller can spread one sheet across frames.

use std::io::Cursor;

use super::scanline::{self, Layout};

#[path = "../../../../../build_support/picture_size.rs"]
mod picture_size;

/// Sheets above this decoded size are streamed per frame instead of cached
/// (the largest enemy atlases decode to ~200 MiB).
pub const MAX_CACHED_SHEET_BYTES: usize = 24 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub struct DecodedSheet {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl DecodedSheet {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn decode(source: &[u8]) -> Result<Self, String> {
        if source.starts_with(b"RIFF") {
            let picture = image::load_from_memory(source).map_err(|error| error.to_string())?;
            let (width, height, rgba) = (
                picture.width(),
                picture.height(),
                picture.into_rgba8().into_raw(),
            );
            return Ok(Self {
                width,
                height,
                rgba,
            });
        }
        let mut decoder = SheetDecoder::new(source)?;
        while !decoder.step(usize::MAX)? {}
        decoder.finish()
    }

    /// Wrap already-decoded RGBA pixels (e.g. from native browser decode).
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Option<Self> {
        let expected = usize::try_from(width)
            .ok()?
            .checked_mul(usize::try_from(height).ok()?)?
            .checked_mul(4)?;
        (width > 0 && height > 0 && rgba.len() == expected).then_some(Self {
            width,
            height,
            rgba,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn byte_len(&self) -> usize {
        self.rgba.len()
    }

    /// The whole sheet as an in-process raw frame (`frames::raw`).
    #[cfg_attr(not(any(test, target_arch = "wasm32")), allow(dead_code))]
    pub fn into_raw_frame(self) -> Vec<u8> {
        super::raw::encode_rgba(self.width, self.height, self.rgba)
    }

    /// Consume the decoded sheet into `(width, height, rgba)` without copying.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn into_rgba(self) -> (u32, u32, Vec<u8>) {
        (self.width, self.height, self.rgba)
    }

    /// The `width` x `height` RGBA rectangle at (`x`, `y`), or `None` when
    /// any part of it lies outside the sheet.
    pub fn crop(&self, x: u32, y: u32, width: u32, height: u32) -> Option<image::RgbaImage> {
        let end_x = x.checked_add(width)?;
        let end_y = y.checked_add(height)?;
        if width == 0 || height == 0 || end_x > self.width || end_y > self.height {
            return None;
        }
        let stride = usize::try_from(self.width).ok()? * 4;
        let row_bytes = usize::try_from(width).ok()? * 4;
        let left = usize::try_from(x).ok()? * 4;
        let mut out = Vec::with_capacity(row_bytes * usize::try_from(height).ok()?);
        for row in y..end_y {
            let start = usize::try_from(row).ok()? * stride + left;
            out.extend_from_slice(self.rgba.get(start..start + row_bytes)?);
        }
        image::RgbaImage::from_raw(width, height, out)
    }
}

/// Decoded byte size declared by a PNG or WebP header, without decoding pixels.
pub fn declared_rgba_bytes(source: &[u8]) -> Option<usize> {
    let (width, height) = picture_size::picture_size(source)?;
    usize::try_from(width)
        .ok()?
        .checked_mul(usize::try_from(height).ok()?)?
        .checked_mul(4)
}

/// Row-stepped full-sheet decode.
pub struct SheetDecoder<'a> {
    reader: png::Reader<Cursor<&'a [u8]>>,
    layout: Layout,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    rows: u32,
}

impl<'a> SheetDecoder<'a> {
    pub fn new(source: &'a [u8]) -> Result<Self, String> {
        let (reader, layout) = scanline::open(source)?;
        let width = reader.info().width;
        let height = reader.info().height;
        let bytes = usize::try_from(width)
            .ok()
            .and_then(|width| width.checked_mul(usize::try_from(height).ok()?))
            .and_then(|pixels| pixels.checked_mul(4))
            .filter(|bytes| *bytes > 0 && *bytes <= super::super::MAX_ASSET_BYTES * 4)
            .ok_or_else(|| "PNG sheet has an unsupported size".to_string())?;
        Ok(Self {
            reader,
            layout,
            width,
            height,
            rgba: vec![0; bytes],
            rows: 0,
        })
    }

    /// Decode up to `max_pixels` more pixels (at least one row). Returns
    /// `true` once every row is decoded.
    pub fn step(&mut self, max_pixels: usize) -> Result<bool, String> {
        let width = usize::try_from(self.width).map_err(|error| error.to_string())?;
        let stride = width * 4;
        let mut budget = max_pixels;
        while self.rows < self.height {
            let row = self
                .reader
                .next_row()
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "PNG ended before its last row".to_string())?;
            let start = usize::try_from(self.rows).map_err(|error| error.to_string())? * stride;
            scanline::copy_rgba(
                self.layout,
                row.data(),
                0,
                width,
                &mut self.rgba[start..start + stride],
            )?;
            self.rows += 1;
            budget = budget.saturating_sub(width.max(1));
            if budget == 0 {
                break;
            }
        }
        Ok(self.rows >= self.height)
    }

    pub fn finish(self) -> Result<DecodedSheet, String> {
        if self.rows < self.height {
            return Err("PNG sheet decode is incomplete".into());
        }
        Ok(DecodedSheet {
            width: self.width,
            height: self.height,
            rgba: self.rgba,
        })
    }
}

#[cfg(test)]
#[path = "sheet_tests.rs"]
mod tests;
