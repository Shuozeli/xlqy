use super::outline::{bitmap, glyf_record, rectangles, Bitmap, CELL};
use super::*;

fn dots(rows: &[&str]) -> Bitmap {
    let mut bitmap = [[false; CELL]; CELL];
    for (row, line) in rows.iter().enumerate() {
        for (column, dot) in line.chars().enumerate() {
            bitmap[row][column] = dot == '#';
        }
    }
    bitmap
}

fn covered(rectangles: &[(u8, u8, u8, u8)]) -> Bitmap {
    let mut bitmap = [[false; CELL]; CELL];
    for &(x0, row0, x1, row1) in rectangles {
        for row in row0..row1 {
            for column in x0..x1 {
                assert!(!bitmap[row as usize][column as usize], "overlap");
                bitmap[row as usize][column as usize] = true;
            }
        }
    }
    bitmap
}

#[test]
fn fon_records_decode_six_dots_per_byte_like_km_dot_font_draw_font() {
    // Arrange: row 0 = 0b1000_0000, 0b0000_0100 -> dots 0 and 11.
    let mut record = [0_u8; 24];
    record[0] = 0x80;
    record[1] = 0x04;

    // Act
    let dots = bitmap(&record);

    // Assert
    assert!(dots[0][0] && dots[0][11]);
    assert_eq!(dots.iter().flatten().filter(|dot| **dot).count(), 2);
}

#[test]
fn rectangles_cover_exactly_the_lit_dots_without_overlap() {
    // Arrange
    let glyph = dots(&["", "..##.", "..##.", ".####", "#....#", "#....#"]);

    // Act
    let rectangles = rectangles(&glyph);

    // Assert
    assert_eq!(covered(&rectangles), glyph);
    assert!(rectangles.contains(&(2, 1, 4, 3)), "{rectangles:?}");
}

#[test]
fn a_blank_cell_has_an_empty_glyf_record() {
    // Arrange
    let blank = [[false; CELL]; CELL];

    // Act
    let (record, x_min, points) = glyf_record(&rectangles(&blank));

    // Assert
    assert_eq!((record.len(), x_min, points), (0, 0, 0));
}

#[test]
fn build_rejects_a_file_without_the_km_dot_font_magic() {
    // Arrange
    let fon = [0_u8; 28];

    // Act
    let error = build(&fon, &[(65, 0, 6)]).unwrap_err();

    // Assert
    assert!(error.contains("header"), "{error}");
}

#[test]
fn build_rejects_a_glyph_index_outside_the_table() {
    // Arrange
    let mut fon = vec![0xBB, 0xAA, 0xBB, 0xAA];
    fon.extend([0_u8; 24]);

    // Act
    let error = build(&fon, &[(65, 1, 6)]).unwrap_err();

    // Assert
    assert!(error.contains("outside"), "{error}");
}

#[test]
fn built_font_is_an_sfnt_with_the_shared_family_name() {
    // Arrange
    let mut fon = vec![0xBB, 0xAA, 0xBB, 0xAA];
    fon.extend([0xFC_u8; 24]);

    // Act
    let font = build(&fon, &[(0x4E00, 0, 12), (65, 0, 6)]).unwrap();

    // Assert
    assert_eq!(&font[..4], &[0, 1, 0, 0]);
    assert_eq!(FAMILY, crate::source_font::FAMILY);
    let family: Vec<u8> = FAMILY.encode_utf16().flat_map(u16::to_be_bytes).collect();
    assert!(font.windows(family.len()).any(|window| window == family));
}
