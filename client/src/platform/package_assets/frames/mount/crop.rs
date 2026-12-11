//! Streaming rectangle extraction matching server::png_frame::decode_rect_crop.

use super::super::super::{AssetReference, PackageRead};
use super::{Layer, MountFrameError};

/// One layer crop: from a decoded XSF cell or the cached decoded sheet when
/// the package has one, otherwise by streaming the sheet's PNG rows.
pub(super) fn layer_rect(
    package: &dyn PackageRead,
    layer: &Layer,
    direction: u32,
    frame: u32,
) -> Result<image::RgbaImage, MountFrameError> {
    let x = frame
        .checked_mul(layer.frame_width)
        .ok_or(MountFrameError::OutOfRange)?;
    let y = direction
        .checked_mul(layer.frame_height)
        .ok_or(MountFrameError::OutOfRange)?;
    rect(
        package,
        layer.sheet,
        x,
        y,
        layer.frame_width,
        layer.frame_height,
    )
}

/// One `width` x `height` rectangle of a sheet at `(x, y)`.
pub(super) fn rect(
    package: &dyn PackageRead,
    sheet: &'static str,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> Result<image::RgbaImage, MountFrameError> {
    let reference = AssetReference::Static(sheet);
    if let Some(cell) = package.decoded_cell(reference, x, y, width, height) {
        return Ok(cell);
    }
    if let Some(decoded) = package.decoded_sheet(reference) {
        return decoded
            .crop(x, y, width, height)
            .ok_or(MountFrameError::OutOfRange);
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
) -> Result<image::RgbaImage, MountFrameError> {
    let end_x = x.checked_add(width).ok_or(MountFrameError::OutOfRange)?;
    let end_y = y.checked_add(height).ok_or(MountFrameError::OutOfRange)?;
    let (mut reader, layout) =
        super::super::scanline::open(source).map_err(MountFrameError::Decode)?;
    if end_x > reader.info().width || end_y > reader.info().height {
        return Err(MountFrameError::OutOfRange);
    }
    let output_len = usize::try_from(width)
        .ok()
        .and_then(|width| width.checked_mul(usize::try_from(height).ok()?))
        .and_then(|pixels| pixels.checked_mul(4))
        .filter(|bytes| *bytes <= 64 * 1024 * 1024)
        .ok_or(MountFrameError::OutOfRange)?;
    let mut output = vec![0_u8; output_len];
    let pixel_x = usize::try_from(x).map_err(|_| MountFrameError::OutOfRange)?;
    let stride = usize::try_from(width).map_err(|_| MountFrameError::OutOfRange)? * 4;
    let mut source_y = 0_u32;
    while let Some(row) = reader
        .next_row()
        .map_err(|error| MountFrameError::Decode(error.to_string()))?
    {
        if source_y >= y && source_y < end_y {
            let target_y =
                usize::try_from(source_y - y).map_err(|_| MountFrameError::OutOfRange)?;
            let start = target_y * stride;
            super::super::scanline::copy_rgba(
                layout,
                row.data(),
                pixel_x,
                stride / 4,
                &mut output[start..start + stride],
            )
            .map_err(MountFrameError::Decode)?;
        }
        source_y = source_y.saturating_add(1);
        if source_y >= end_y {
            break;
        }
    }
    if source_y < end_y {
        return Err(MountFrameError::Decode(
            "PNG ended before requested mount frame row".into(),
        ));
    }
    image::RgbaImage::from_raw(width, height, output)
        .ok_or(MountFrameError::OutOfRange)
}
