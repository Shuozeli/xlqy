//! The visible box of an RGBA8 frame and the copy of its pixels.

/// `(x, y, width, height)` inside a `full_width` x `full_height` canvas.
pub(crate) type PixelBox = (u32, u32, u32, u32);

/// The bounding box of pixels with any alpha; `None` for a fully transparent
/// frame. This is the original's per-frame minimal box (`TmImgFrame`).
pub(crate) fn opaque_bounds(data: &[u8], width: u32, height: u32) -> Option<PixelBox> {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || data.len() < w * h * 4 {
        return None;
    }
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0usize, 0usize);
    for (y, row) in data.chunks_exact(w * 4).take(h).enumerate() {
        let mut columns = row.chunks_exact(4).enumerate().filter(|(_, px)| px[3] != 0);
        let Some((first, _)) = columns.next() else {
            continue;
        };
        let last = columns.last().map_or(first, |(x, _)| x);
        left = left.min(first);
        right = right.max(last + 1);
        top = top.min(y);
        bottom = y + 1;
    }
    (right > left).then(|| {
        (
            left as u32,
            top as u32,
            (right - left) as u32,
            (bottom - top) as u32,
        )
    })
}

/// `bounds` grown by one pixel on each side, inside the canvas: bilinear
/// filtering at the crop's edge then blends with the same transparent
/// neighbours as on the full canvas.
pub(crate) fn padded(bounds: PixelBox, full_width: u32, full_height: u32) -> PixelBox {
    let (x, y, width, height) = bounds;
    let left = x.saturating_sub(1);
    let top = y.saturating_sub(1);
    let right = (x + width + 1).min(full_width);
    let bottom = (y + height + 1).min(full_height);
    (left, top, right - left, bottom - top)
}

/// The pixels of `area` copied out of an RGBA8 canvas `full_width` wide.
pub(crate) fn copy_area(data: &[u8], full_width: u32, area: PixelBox) -> Vec<u8> {
    let (x, y, width, height) = area;
    let stride = full_width as usize * 4;
    let row_bytes = width as usize * 4;
    let mut kept = Vec::with_capacity(row_bytes * height as usize);
    for row in y..y + height {
        let start = row as usize * stride + x as usize * 4;
        kept.extend_from_slice(&data[start..start + row_bytes]);
    }
    kept
}
