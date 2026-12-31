//! BC7 blocks on their way to the image loader, like `frames::raw` for RGBA:
//! the blocks (or their pixels) first, then the box they were cut from.

const MAGIC: &[u8; 8] = b"XLQYBC7\0";
pub const TRAILER: usize = 32;

/// The part of a frame that its texture holds, in texture pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeptBox {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub full_width: u32,
    pub full_height: u32,
}

impl KeptBox {
    /// Whole blocks that begin inside the frame.
    pub(super) fn is_valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.width % super::BLOCK == 0
            && self.height % super::BLOCK == 0
            && self.x < self.full_width
            && self.y < self.full_height
    }
}

/// `blocks` with the box they were cut from behind them.
pub fn join(mut blocks: Vec<u8>, kept: KeptBox) -> Vec<u8> {
    blocks.reserve_exact(TRAILER);
    blocks.extend_from_slice(MAGIC);
    for side in [
        kept.x,
        kept.y,
        kept.width,
        kept.height,
        kept.full_width,
        kept.full_height,
    ] {
        blocks.extend_from_slice(&side.to_le_bytes());
    }
    blocks
}

/// The RGBA pixels of `blocks`, a picture that is `width` pixels wide.
pub fn pixels(blocks: &[u8], width: u32) -> Vec<u8> {
    const SIDE: usize = super::BLOCK as usize;
    const PIXEL: usize = 4;
    let (width, pitch) = (width as usize, width as usize * PIXEL);
    let mut pixels = vec![0; blocks.len() * PIXEL];
    for (index, block) in blocks.chunks_exact(super::BLOCK_BYTES).enumerate() {
        let (row, column) = (index / (width / SIDE), index % (width / SIDE));
        let start = row * SIDE * pitch + column * SIDE * PIXEL;
        bcdec_rs::bc7(block, &mut pixels[start..], pitch);
    }
    pixels
}

/// The box of `bytes`, which keep only the blocks or pixels; `None` (and `bytes`
/// unchanged) for anything else.
pub fn split_off(bytes: &mut Vec<u8>) -> Option<KeptBox> {
    let length = bytes.len().checked_sub(TRAILER)?;
    let trailer = &bytes[length..];
    if trailer[..8] != MAGIC[..] {
        return None;
    }
    let side = |field: usize| super::u32_at(trailer, 8 + 4 * field).map(|side| side as u32);
    let kept = KeptBox {
        x: side(0)?,
        y: side(1)?,
        width: side(2)?,
        height: side(3)?,
        full_width: side(4)?,
        full_height: side(5)?,
    };
    let area = kept.width as usize * kept.height as usize;
    if !kept.is_valid() || (length != area && length != 4 * area) {
        return None;
    }
    bytes.truncate(length);
    Some(kept)
}
