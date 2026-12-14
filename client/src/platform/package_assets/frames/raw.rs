//! In-process RGBA frame bytes handed from the `xlqy` asset reader to the
//! client's image loader. Generated frames are composed as RGBA; encoding
//! them as PNG only for Bevy to decode them again cost more than composing.
//! These bytes never leave the process and are never served.
//!
//! The pixels come first and the size follows them, so taking the pixels out
//! of an owned frame ([`into_rgba`]) and framing owned pixels ([`encode`])
//! copy nothing: a whole monster sheet is 24 MiB.

const MAGIC: &[u8; 8] = b"XLQYRGBA";
/// Spare capacity that lets `encode_rgba` keep the pixel buffer in place.
pub const TRAILER: usize = 16;

/// `image` followed by the frame trailer, reusing its pixel buffer.
pub fn encode(image: image::RgbaImage) -> Vec<u8> {
    let (width, height) = image.dimensions();
    encode_rgba(width, height, image.into_raw())
}

/// `width` x `height` RGBA pixels followed by the frame trailer.
pub fn encode_rgba(width: u32, height: u32, mut rgba: Vec<u8>) -> Vec<u8> {
    rgba.reserve_exact(TRAILER);
    push_trailer(&mut rgba, width, height);
    rgba
}

fn push_trailer(bytes: &mut Vec<u8>, width: u32, height: u32) {
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
}

/// A transparent `width` x `height` frame, for callers that fill the
/// pixels (`pixels_mut`) piece by piece.
#[cfg_attr(not(any(test, target_arch = "wasm32")), allow(dead_code))]
pub fn blank(width: u32, height: u32) -> Option<Vec<u8>> {
    let pixels = usize::try_from(width).ok()?.checked_mul(usize::try_from(height).ok()?)?.checked_mul(4)?;
    // A zeroed allocation (no pass over the pixels), then the trailer.
    let mut bytes = vec![0_u8; pixels.checked_add(TRAILER)?];
    bytes.truncate(pixels);
    push_trailer(&mut bytes, width, height);
    Some(bytes)
}

/// The pixel bytes of a frame built by `blank`.
#[cfg_attr(not(any(test, target_arch = "wasm32")), allow(dead_code))]
pub fn pixels_mut(bytes: &mut [u8]) -> &mut [u8] {
    let pixels = bytes.len() - TRAILER;
    &mut bytes[..pixels]
}

/// `(width, height, rgba)` when `bytes` is a complete, consistent frame.
pub fn decode(bytes: &[u8]) -> Option<(u32, u32, &[u8])> {
    let (pixels, trailer) = bytes.split_at_checked(bytes.len().checked_sub(TRAILER)?)?;
    if &trailer[..8] != MAGIC {
        return None;
    }
    let width = u32::from_le_bytes(trailer[8..12].try_into().ok()?);
    let height = u32::from_le_bytes(trailer[12..16].try_into().ok()?);
    let expected = usize::try_from(width)
        .ok()?
        .checked_mul(usize::try_from(height).ok()?)?
        .checked_mul(4)?;
    (width > 0 && height > 0 && pixels.len() == expected).then_some((width, height, pixels))
}

/// The pixels of an owned raw frame in their own buffer, without copying:
/// `(width, height, rgba)`, or the original `bytes` when not a raw frame.
pub fn into_rgba(mut bytes: Vec<u8>) -> Result<(u32, u32, Vec<u8>), Vec<u8>> {
    let Some((width, height, pixel_len)) = decode(&bytes).map(|(w, h, px)| (w, h, px.len())) else {
        return Err(bytes);
    };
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
        let bytes = encode(image);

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
        let mut bytes = encode(image);
        bytes.remove(0);

        // Act
        let decoded = decode(&bytes);

        // Assert
        assert_eq!(decoded, None);
    }

    #[test]
    fn the_pixels_keep_their_buffer_from_blank_frame_to_rgba() {
        // Arrange
        let mut bytes = blank(3, 2).unwrap();
        pixels_mut(&mut bytes).fill(7);
        let buffer = bytes.as_ptr();

        // Act
        let (width, height, rgba) = into_rgba(bytes).unwrap();

        // Assert
        assert_eq!((width, height, rgba.as_slice()), (3, 2, &[7_u8; 24][..]));
        assert_eq!(rgba.as_ptr(), buffer);
    }
}
