//! Pictures stored the way the graphics card keeps them (`.xbp`, written by
//! `tools/block_pictures.py`): BC7 blocks take a quarter of the memory of
//! RGBA and are uploaded as they are, without a decoded copy.
//!
//! ```text
//! "XBP1"  columns rows width height   u16 each; the size of one frame
//! columns * rows times, row by row:
//!     x y width height                u16 each; the kept box of the frame,
//!                                     whole blocks, maybe past its edge;
//!                                     no width for an empty frame
//!     start length                    u32 each; in the bytes after the table
//! each frame: chunks of u32 length + one zstd frame of at most 256 KiB
//! ```
//!
//! [`BlockDecoder`] unpacks one frame chunk by chunk, so a large picture is
//! spread over several slices of the frame budget.

use std::io::Read;

mod raw;
pub use raw::{join, pixels, split_off, KeptBox, TRAILER};

/// The kind of file, also the extension that names the image loader.
pub const EXTENSION: &str = "xbp";
/// Where they are in the package, with the path of the original.
pub const FOLDER: &str = "bc/";
const MAGIC: &[u8; 4] = b"XBP1";
const HEADER: usize = 12;
const ENTRY: usize = 16;
const BLOCK: u32 = 4;
/// BC7 bytes of one block, which has 16 pixels.
const BLOCK_BYTES: usize = 16;
const MAX_CHUNK: usize = 256 * 1024;
/// A block of clear pixels (BC7 mode 6, all zero).
const CLEAR: [u8; BLOCK_BYTES] = {
    let mut block = [0; BLOCK_BYTES];
    block[0] = 0x40;
    block
};

fn u16_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes(
        bytes.get(at..at + 2)?.try_into().ok()?,
    )))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?)).ok()
}

/// One frame of an `.xbp` file on its way to a texture.
pub struct BlockDecoder {
    kept: KeptBox,
    packed: Vec<u8>,
    at: usize,
    blocks: Vec<u8>,
    expected: usize,
}

impl BlockDecoder {
    /// `None` when `file` is no `.xbp` or has no such frame.
    pub fn new(file: &[u8], column: u32, row: u32) -> Option<Self> {
        if file.get(..4)? != MAGIC {
            return None;
        }
        let head = |field: usize| u16_at(file, 4 + 2 * field);
        let (columns, rows, full_width, full_height) = (head(0)?, head(1)?, head(2)?, head(3)?);
        if column >= columns || row >= rows || full_width == 0 || full_height == 0 {
            return None;
        }
        let entry = HEADER + (row * columns + column) as usize * ENTRY;
        let side = |field: usize| u16_at(file, entry + 2 * field);
        let (x, y, width, height) = (side(0)?, side(1)?, side(2)?, side(3)?);
        let body = HEADER + (columns * rows) as usize * ENTRY;
        let start = body.checked_add(u32_at(file, entry + 8)?)?;
        let packed = file.get(start..start.checked_add(u32_at(file, entry + 12)?)?)?;
        if width == 0 {
            let kept = KeptBox {
                x: 0,
                y: 0,
                width: BLOCK,
                height: BLOCK,
                full_width,
                full_height,
            };
            return Some(Self {
                kept,
                packed: Vec::new(),
                at: 0,
                blocks: CLEAR.to_vec(),
                expected: BLOCK_BYTES,
            });
        }
        let kept = KeptBox {
            x,
            y,
            width,
            height,
            full_width,
            full_height,
        };
        if !kept.is_valid() {
            return None;
        }
        // One byte for each pixel.
        let expected = width as usize * height as usize;
        let mut blocks = Vec::new();
        blocks.reserve_exact(expected + TRAILER);
        Some(Self {
            kept,
            packed: packed.to_vec(),
            at: 0,
            blocks,
            expected,
        })
    }

    /// Unpack one more chunk; `true` once the frame is complete.
    pub fn step(&mut self) -> Result<bool, &'static str> {
        if self.at < self.packed.len() {
            const DAMAGED: &str = "damaged block picture";
            let length = u32_at(&self.packed, self.at).ok_or(DAMAGED)?;
            let start = self.at + 4;
            let chunk = self.packed.get(start..start + length).ok_or(DAMAGED)?;
            let room = (self.expected - self.blocks.len()).min(MAX_CHUNK);
            let mut reader = ruzstd::decoding::StreamingDecoder::new(chunk).map_err(|_| DAMAGED)?;
            let read = reader
                .by_ref()
                .take(room as u64 + 1)
                .read_to_end(&mut self.blocks)
                .map_err(|_| DAMAGED)?;
            if read == 0 || read > room {
                return Err(DAMAGED);
            }
            self.at = start + length;
        }
        if self.at < self.packed.len() {
            return Ok(false);
        }
        if self.blocks.len() == self.expected {
            Ok(true)
        } else {
            Err("incomplete block picture")
        }
    }

    /// The blocks and their box for the image loader (`raw`); call once
    /// `step` returned `true`.
    pub fn finish(self) -> Vec<u8> {
        raw::join(self.blocks, self.kept)
    }

    /// The whole frame at once, for readers that are not on the game thread.
    pub fn decode(file: &[u8], column: u32, row: u32) -> Option<Vec<u8>> {
        let mut decoder = Self::new(file, column, row)?;
        while !decoder.step().ok()? {}
        Some(decoder.finish())
    }
}

#[cfg(all(test, not(feature = "godot_host")))]
mod tests;
