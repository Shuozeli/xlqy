//! In-process RGBA frame bytes handed from the `xlqy` asset reader to the
//! client's image loader. Generated frames are composed as RGBA; encoding
//! them as PNG only for Bevy to decode them again cost more than composing.
//! These bytes never leave the process and are never served.

const MAGIC: &[u8; 8] = b"XLQYRGBA";
const HEADER: usize = 16;

/// Prefix `image` with the frame header.
pub fn encode(image: &image::RgbaImage) -> Vec<u8> {
    encode_rgba(image.width(), image.height(), image.as_raw())
}

/// Prefix `width` x `height` RGBA pixels with the frame header.
pub fn encode_rgba(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(HEADER + rgba.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(rgba);
    bytes
}

/// A transparent `width` x `height` frame, for callers that fill the
/// pixels (after the header, `pixels_mut`) piece by piece.
#[cfg_attr(not(any(test, target_arch = "wasm32")), allow(dead_code))]
pub fn blank(width: u32, height: u32) -> Option<Vec<u8>> {
    let pixels = usize::try_from(width).ok()?.checked_mul(usize::try_from(height).ok()?)?.checked_mul(4)?;
    // A zeroed allocation (no pass over the pixels), then the header.
    let mut bytes = vec![0_u8; HEADER.checked_add(pixels)?];
    bytes[..HEADER].copy_from_slice(&encode_rgba(width, height, &[]));
    Some(bytes)
}

/// The pixel bytes of a frame built by `blank`.
#[cfg_attr(not(any(test, target_arch = "wasm32")), allow(dead_code))]
pub fn pixels_mut(bytes: &mut [u8]) -> &mut [u8] {
    &mut bytes[HEADER..]
}

/// `(width, height, rgba)` when `bytes` is a complete, consistent frame.
pub fn decode(bytes: &[u8]) -> Option<(u32, u32, &[u8])> {
    let header = bytes.get(..HEADER)?;
    if &header[..8] != MAGIC {
        return None;
    }
    let width = u32::from_le_bytes(header[8..12].try_into().ok()?);
    let height = u32::from_le_bytes(header[12..16].try_into().ok()?);
    let pixels = &bytes[HEADER..];
    let expected = usize::try_from(width)
        .ok()?
        .checked_mul(usize::try_from(height).ok()?)?
        .checked_mul(4)?;
    (width > 0 && height > 0 && pixels.len() == expected).then_some((width, height, pixels))
}

/// Consume an owned raw frame buffer in place without allocating a second
/// RGBA buffer, returning `(width, height, rgba)` or the original `bytes`
/// unchanged when not a raw frame.
pub fn into_rgba(mut bytes: Vec<u8>) -> Result<(u32, u32, Vec<u8>), Vec<u8>> {
    let Some((width, height, pixel_len)) = decode(&bytes).map(|(w, h, px)| (w, h, px.len())) else {
        return Err(bytes);
    };
    bytes.copy_within(HEADER.., 0);
    bytes.truncate(pixel_len);
    Ok((width, height, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_frame_round_trips_dimensions_and_pixels() {
        // Arrange
        let image = image::RgbaImage::from_raw(2, 1, vec![1, 2, 3, 4, 5, 6, 7, 8]).unwrap();

        // Act
        let bytes = encode(&image);

        // Assert
        assert_eq!(decode(&bytes), Some((2, 1, &[1, 2, 3, 4, 5, 6, 7, 8][..])));
        assert_eq!(
            into_rgba(bytes),
            Ok((2, 1, vec![1, 2, 3, 4, 5, 6, 7, 8]))
        );
    }

    #[test]
    fn png_bytes_are_not_raw_frames() {
        // Arrange
        let png = b"\x89PNG\r\n\x1a\n0000000000000000";

        // Act
        let decoded = decode(png);

        // Assert
        assert_eq!(decoded, None);
    }

    #[test]
    fn truncated_raw_frame_is_rejected() {
        // Arrange
        let image = image::RgbaImage::from_raw(2, 1, vec![9; 8]).unwrap();
        let mut bytes = encode(&image);
        bytes.pop();

        // Act
        let decoded = decode(&bytes);

        // Assert
        assert_eq!(decoded, None);
    }
}
