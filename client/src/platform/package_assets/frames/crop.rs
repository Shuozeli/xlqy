//! The server's `/sprite` grid rule, applied to packaged PNG bytes.
//! A decoded XSF cell (`package_assets::xsf`) or a cached decoded sheet is
//! cropped directly; an uncached (oversized) sheet decodes only one PNG
//! scanline and the requested frame at a time.

use super::super::PackageRead;
use super::{FrameError, SpriteFrameKey, MAX_LOGICAL_SIDE};

const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;

pub(super) fn render_rgba(
    package: &dyn PackageRead,
    key: &SpriteFrameKey,
) -> Result<image::RgbaImage, FrameError> {
    if let Some((width, height)) = package.sheet_size(key.sheet_reference()) {
        let (x, y, width, height) = frame_rect(width, height, key)?;
        if let Some(cell) = package.decoded_cell(key.sheet_reference(), x, y, width, height) {
            return Ok(cell);
        }
    }
    if let Some(sheet) = package.decoded_sheet(key.sheet_reference()) {
        let (x, y, width, height) = frame_rect(sheet.width(), sheet.height(), key)?;
        return sheet
            .crop(x, y, width, height)
            .ok_or(FrameError::OutOfRange);
    }
    let bytes = package.read(key.sheet_reference())?;
    stream_rgba(&bytes, key)
}

/// The frame rectangle `(x, y, width, height)` inside a sheet.
fn frame_rect(
    sheet_width: u32,
    sheet_height: u32,
    key: &SpriteFrameKey,
) -> Result<(u32, u32, u32, u32), FrameError> {
    // Match server::ws::sprite_crop_dimensions: use the declared grid only
    // when both divisors are nonzero and both sheet dimensions divide evenly.
    let (width, height) = if key.columns > 0
        && key.rows > 0
        && sheet_width % key.columns == 0
        && sheet_height % key.rows == 0
    {
        (sheet_width / key.columns, sheet_height / key.rows)
    } else {
        (key.logical_width, key.logical_height)
    };
    // The server caps fw/fh at 4096. Also cap physical grid cells, which can
    // exceed logical geometry, before allocating the decoded frame buffer.
    if width == 0 || height == 0 || width > MAX_LOGICAL_SIDE || height > MAX_LOGICAL_SIDE {
        return Err(FrameError::InvalidGeometry);
    }
    let x = key.frame.checked_mul(width).ok_or(FrameError::OutOfRange)?;
    let y = key
        .direction
        .checked_mul(height)
        .ok_or(FrameError::OutOfRange)?;
    let end_x = x.checked_add(width).ok_or(FrameError::OutOfRange)?;
    let end_y = y.checked_add(height).ok_or(FrameError::OutOfRange)?;
    if end_x > sheet_width || end_y > sheet_height {
        return Err(FrameError::OutOfRange);
    }
    let output_len = usize::try_from(width)
        .ok()
        .and_then(|width| width.checked_mul(usize::try_from(height).ok()?))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(FrameError::InvalidGeometry)?;
    if output_len > MAX_FRAME_BYTES {
        return Err(FrameError::InvalidGeometry);
    }
    Ok((x, y, width, height))
}

fn stream_rgba(source: &[u8], key: &SpriteFrameKey) -> Result<image::RgbaImage, FrameError> {
    let (mut reader, layout) = super::scanline::open(source).map_err(FrameError::Decode)?;
    let (x, y, width, height) = frame_rect(reader.info().width, reader.info().height, key)?;
    let end_y = y + height;
    let output_stride = usize::try_from(width).map_err(|_| FrameError::InvalidGeometry)? * 4;
    let mut output = vec![0_u8; output_stride * height as usize];
    let pixel_x = usize::try_from(x).map_err(|_| FrameError::InvalidGeometry)?;
    let mut source_y = 0_u32;
    while let Some(row) = reader
        .next_row()
        .map_err(|error| FrameError::Decode(error.to_string()))?
    {
        if source_y >= y && source_y < end_y {
            let target_y =
                usize::try_from(source_y - y).map_err(|_| FrameError::InvalidGeometry)?;
            let start = target_y * output_stride;
            super::scanline::copy_rgba(
                layout,
                row.data(),
                pixel_x,
                output_stride / 4,
                &mut output[start..start + output_stride],
            )
            .map_err(FrameError::Decode)?;
        }
        source_y = source_y.saturating_add(1);
        if source_y >= end_y {
            break;
        }
    }
    if source_y < end_y {
        return Err(FrameError::Decode(
            "PNG ended before requested frame row".into(),
        ));
    }

    image::RgbaImage::from_raw(width, height, output).ok_or(FrameError::InvalidGeometry)
}
