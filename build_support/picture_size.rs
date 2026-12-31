//! Width and height of a PNG or WebP picture from the start of its file.

/// How much of the file [`picture_size`] looks at.
pub const HEADER_BYTES: usize = 30;

pub fn picture_size(file: &[u8]) -> Option<(u32, u32)> {
    let head: &[u8; HEADER_BYTES] = file.first_chunk()?;
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        let number = |at: usize| u32::from_be_bytes(head[at..at + 4].try_into().unwrap());
        return Some((number(16), number(20)));
    }
    if !head.starts_with(b"RIFF") || &head[8..12] != b"WEBP" {
        return None;
    }
    let number = |at: usize, bytes: usize| {
        (0..bytes).fold(0, |sum, byte| {
            sum | u32::from(head[at + byte]) << (8 * byte)
        })
    };
    match &head[12..16] {
        b"VP8X" => Some((number(24, 3) + 1, number(27, 3) + 1)),
        b"VP8L" => Some((
            (number(21, 4) & 0x3fff) + 1,
            (number(21, 4) >> 14 & 0x3fff) + 1,
        )),
        b"VP8 " => Some((number(26, 2) & 0x3fff, number(28, 2) & 0x3fff)),
        _ => None,
    }
}
