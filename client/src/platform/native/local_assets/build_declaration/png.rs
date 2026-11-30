//! Bounded build-time PNG header check. Runtime decoding still validates full image data.

use std::io::Read;
use std::path::Path;

use super::Result;

const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
const HEADER_BYTES: usize = 33;

pub(super) fn validate_ihdr(path: &Path, id: &str) -> Result<()> {
    let mut file = std::fs::File::open(path)
        .map_err(|error| format!("asset {id:?} PNG is unreadable: {error}"))?;
    let mut header = [0_u8; HEADER_BYTES];
    file.read_exact(&mut header)
        .map_err(|_| format!("asset {id:?} has a truncated PNG header"))?;

    let width = u32::from_be_bytes([header[16], header[17], header[18], header[19]]);
    let height = u32::from_be_bytes([header[20], header[21], header[22], header[23]]);
    let valid_depth = matches!(
        (header[24], header[25]),
        (1 | 2 | 4 | 8 | 16, 0) | (8 | 16, 2) | (1 | 2 | 4 | 8, 3) | (8 | 16, 4 | 6)
    );
    let stored_crc = u32::from_be_bytes([header[29], header[30], header[31], header[32]]);
    if header[..8] != PNG_SIGNATURE
        || header[8..12] != [0, 0, 0, 13]
        || header[12..16] != *b"IHDR"
        || width == 0
        || height == 0
        || !valid_depth
        || header[26] != 0
        || header[27] != 0
        || header[28] > 1
        || stored_crc != crc32(&header[12..29])
    {
        return Err(format!("asset {id:?} has an invalid PNG signature/IHDR"));
    }
    Ok(())
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 0 {
                crc >> 1
            } else {
                (crc >> 1) ^ 0xedb8_8320
            };
        }
    }
    !crc
}
