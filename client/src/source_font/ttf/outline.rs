//! `KmDotFont` bitmaps (`song12.fon`) as TrueType outlines.
//!
//! Every lit dot becomes part of an axis-aligned rectangle on the 12×12
//! pixel grid, so a rasterizer at 12 px per em covers whole pixels only:
//! the glyph renders exactly like `KmDotFont::DrawFont`, with no smoothing.

/// Source glyph cell (`FONT_WIDTH` × `FONT_HEIGHT`, KmDotFont.h).
pub const CELL: usize = 12;
/// Bytes per glyph in `song12.fon`: 12 rows × 2 bytes of 6 dots each.
pub const GLYPH_BYTES: usize = 24;
/// Font units per source pixel; `UNITS_PER_EM` = 12 pixels.
pub const UNITS_PER_PIXEL: i16 = 16;
pub const UNITS_PER_EM: u16 = CELL as u16 * UNITS_PER_PIXEL as u16;

pub type Bitmap = [[bool; CELL]; CELL];

/// One glyph as `KmDotFont::DrawFont` reads it: row-major, the top 6 bits of
/// each byte, most significant bit first.
pub fn bitmap(record: &[u8]) -> Bitmap {
    let mut dots = [[false; CELL]; CELL];
    for (row, line) in dots.iter_mut().enumerate() {
        for (column, dot) in line.iter_mut().enumerate() {
            let byte = record[row * 2 + column / 6];
            *dot = byte & (0x80 >> (column % 6)) != 0;
        }
    }
    dots
}

/// Non-overlapping rectangles `(x0, row0, x1, row1)` (end-exclusive) that
/// cover exactly the lit dots: horizontal runs, merged downwards while the
/// next row repeats the same run.
pub fn rectangles(dots: &Bitmap) -> Vec<(u8, u8, u8, u8)> {
    let mut open: Vec<(u8, u8, u8)> = Vec::new();
    let mut done = Vec::new();
    for row in 0..=CELL {
        let runs = if row < CELL {
            runs(&dots[row])
        } else {
            Vec::new()
        };
        let mut next = Vec::new();
        for (x0, x1, top) in open.drain(..) {
            if runs.contains(&(x0, x1)) {
                next.push((x0, x1, top));
            } else {
                done.push((x0, top, x1, row as u8));
            }
        }
        for (x0, x1) in runs {
            if !next.iter().any(|run| run.0 == x0 && run.1 == x1) {
                next.push((x0, x1, row as u8));
            }
        }
        open = next;
    }
    done.sort_unstable();
    done
}

fn runs(line: &[bool; CELL]) -> Vec<(u8, u8)> {
    let mut runs = Vec::new();
    let mut start = None;
    for column in 0..=CELL {
        let lit = column < CELL && line[column];
        match (lit, start) {
            (true, None) => start = Some(column as u8),
            (false, Some(x0)) => {
                runs.push((x0, column as u8));
                start = None;
            }
            _ => {}
        }
    }
    runs
}

/// A simple `glyf` record (no instructions) and its x minimum, or an empty
/// record for a blank cell. Baseline sits on the cell's bottom edge, so the
/// font's ascent is the full 12 px cell and its descent is zero.
pub fn glyf_record(rectangles: &[(u8, u8, u8, u8)]) -> (Vec<u8>, i16, usize) {
    if rectangles.is_empty() {
        return (Vec::new(), 0, 0);
    }
    let unit = UNITS_PER_PIXEL;
    let points: Vec<[(i16, i16); 4]> = rectangles
        .iter()
        .map(|&(x0, row0, x1, row1)| {
            let (left, right) = (i16::from(x0) * unit, i16::from(x1) * unit);
            let top = (CELL as i16 - i16::from(row0)) * unit;
            let bottom = (CELL as i16 - i16::from(row1)) * unit;
            // Clockwise in y-up font space (TrueType outer contour).
            [(left, bottom), (left, top), (right, top), (right, bottom)]
        })
        .collect();
    let all = points.iter().flatten();
    let x_min = all.clone().map(|point| point.0).min().unwrap_or(0);
    let x_max = all.clone().map(|point| point.0).max().unwrap_or(0);
    let y_min = all.clone().map(|point| point.1).min().unwrap_or(0);
    let y_max = all.map(|point| point.1).max().unwrap_or(0);

    let mut record = Vec::new();
    for value in [points.len() as i16, x_min, y_min, x_max, y_max] {
        record.extend_from_slice(&value.to_be_bytes());
    }
    for contour in 0..points.len() {
        record.extend_from_slice(&((contour * 4 + 3) as u16).to_be_bytes());
    }
    record.extend_from_slice(&0_u16.to_be_bytes());
    let (mut flags, mut xs, mut ys) = (Vec::new(), Vec::new(), Vec::new());
    let mut previous = (0_i16, 0_i16);
    for &point in points.iter().flatten() {
        let mut flag = 0x01; // ON_CURVE_POINT
        flag |= delta(point.0 - previous.0, 0x02, 0x10, &mut xs);
        flag |= delta(point.1 - previous.1, 0x04, 0x20, &mut ys);
        flags.push(flag);
        previous = point;
    }
    record.extend(flags);
    record.extend(xs);
    record.extend(ys);
    while record.len() % 4 != 0 {
        record.push(0);
    }
    (record, x_min, points.len() * 4)
}

/// Encodes one coordinate delta (always within one byte on a 12 px grid).
fn delta(value: i16, short: u8, same_or_positive: u8, output: &mut Vec<u8>) -> u8 {
    if value == 0 {
        return same_or_positive;
    }
    output.push(value.unsigned_abs() as u8);
    if value > 0 {
        short | same_or_positive
    } else {
        short
    }
}
