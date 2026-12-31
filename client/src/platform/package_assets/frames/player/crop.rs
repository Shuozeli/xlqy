//! Memory-bounded rectangle extraction matching server::png_frame.

use super::super::super::{AssetReference, PackageRead};
use super::super::layers::PLAYER;
use super::PlayerFrameError;

/// A layer is at most the whole canvas, enlarged.
const MAX_LAYER_BYTES: usize = (320 * 240 * 4 * PLAYER * PLAYER) as usize;

/// One layer crop: from a decoded XSF cell or the cached decoded sheet when
/// the package has one, otherwise by streaming the sheet's PNG rows.
pub(super) fn layer_rect(
    package: &dyn PackageRead,
    sheet: &'static str,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> Result<image::RgbaImage, PlayerFrameError> {
    let reference = AssetReference::Static(sheet);
    if let Some(cell) = package.decoded_cell(reference, x, y, width, height) {
        if u64::from(width) * u64::from(height) * 4 > MAX_LAYER_BYTES as u64 {
            return Err(PlayerFrameError::OutOfRange);
        }
        return Ok(cell);
    }
    if let Some(decoded) = package.decoded_sheet(reference) {
        if u64::from(width) * u64::from(height) * 4 > MAX_LAYER_BYTES as u64 {
            return Err(PlayerFrameError::OutOfRange);
        }
        return decoded
            .crop(x, y, width, height)
            .ok_or(PlayerFrameError::OutOfRange);
    }
    let bytes = package.read(reference)?;
    decode_rect(&bytes, x, y, width, height)
}

fn decode_rect(
    source: &[u8],
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> Result<image::RgbaImage, PlayerFrameError> {
    let (mut reader, layout) =
        super::super::scanline::open(source).map_err(PlayerFrameError::Decode)?;
    let end_x = x.checked_add(width).ok_or(PlayerFrameError::OutOfRange)?;
    let end_y = y.checked_add(height).ok_or(PlayerFrameError::OutOfRange)?;
    if width == 0 || height == 0 || end_x > reader.info().width || end_y > reader.info().height {
        return Err(PlayerFrameError::OutOfRange);
    }
    let output_len = usize::try_from(width)
        .ok()
        .and_then(|width| width.checked_mul(usize::try_from(height).ok()?))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(PlayerFrameError::OutOfRange)?;
    if output_len > MAX_LAYER_BYTES {
        return Err(PlayerFrameError::OutOfRange);
    }
    let mut output = vec![0_u8; output_len];
    let pixel_x = usize::try_from(x).map_err(|_| PlayerFrameError::OutOfRange)?;
    let stride = usize::try_from(width).map_err(|_| PlayerFrameError::OutOfRange)? * 4;
    let mut source_y = 0_u32;
    while let Some(row) = reader
        .next_row()
        .map_err(|error| PlayerFrameError::Decode(error.to_string()))?
    {
        if source_y >= y && source_y < end_y {
            let target_y =
                usize::try_from(source_y - y).map_err(|_| PlayerFrameError::OutOfRange)?;
            let start = target_y * stride;
            super::super::scanline::copy_rgba(
                layout,
                row.data(),
                pixel_x,
                stride / 4,
                &mut output[start..start + stride],
            )
            .map_err(PlayerFrameError::Decode)?;
        }
        source_y = source_y.saturating_add(1);
        if source_y >= end_y {
            break;
        }
    }
    if source_y < end_y {
        return Err(PlayerFrameError::Decode(
            "PNG ended before requested row".into(),
        ));
    }
    image::RgbaImage::from_raw(width, height, output).ok_or(PlayerFrameError::OutOfRange)
}
