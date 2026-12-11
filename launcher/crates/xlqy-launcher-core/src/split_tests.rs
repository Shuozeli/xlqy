use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Mutex;

use super::*;

/// Decode like the client's `scanline.rs`: ALPHA | STRIP_16, then 8-bit
/// RGBA or gray+alpha copied out as RGBA.
fn client_rgba(png_bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    decoder.set_transformations(Transformations::ALPHA | Transformations::STRIP_16);
    let mut reader = decoder.read_info().unwrap();
    let (width, height) = (reader.info().width, reader.info().height);
    let layout = reader.output_color_type();
    let mut out = Vec::new();
    while let Some(row) = reader.next_row().unwrap() {
        match layout {
            (ColorType::Rgba, BitDepth::Eight) => out.extend_from_slice(&row.data()[..width as usize * 4]),
            (ColorType::GrayscaleAlpha, BitDepth::Eight) => {
                let (pixels, _) = row.data()[..width as usize * 2].as_chunks::<2>();
                for &[gray, alpha] in pixels {
                    out.extend_from_slice(&[gray, gray, gray, alpha]);
                }
            }
            other => panic!("unexpected client layout {other:?}"),
        }
    }
    (width, height, out)
}

/// `crop.rs`: the RGBA of cell (`direction`, `frame`) of a decoded sheet.
fn crop(sheet: &(u32, u32, Vec<u8>), columns: u32, rows: u32, direction: u32, frame: u32) -> Vec<u8> {
    let (width, height, rgba) = sheet;
    let (cw, ch) = (width / columns, height / rows);
    let mut out = Vec::new();
    for y in direction * ch..(direction + 1) * ch {
        let start = (y * width + frame * cw) as usize * 4;
        out.extend_from_slice(&rgba[start..start + cw as usize * 4]);
    }
    out
}

fn encode(
    color: ColorType,
    width: u32,
    height: u32,
    data: &[u8],
    palette: Option<&[u8]>,
    trns: Option<&[u8]>,
) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(color);
        encoder.set_depth(BitDepth::Eight);
        if let Some(palette) = palette {
            encoder.set_palette(palette.to_vec());
        }
        if let Some(trns) = trns {
            encoder.set_trns(trns.to_vec());
        }
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(data).unwrap();
    }
    bytes
}

/// Width over the 4096 edge limit, `rows` tall, indexed 8-bit with tRNS.
fn indexed_sheet(width: u32, rows: u32) -> Vec<u8> {
    let palette: Vec<u8> = (0..16u8).flat_map(|i| [i * 15, 255 - i * 15, i * 7]).collect();
    // Shorter than the palette: entries past it are opaque.
    let trns = [0_u8, 128, 255, 7];
    let data: Vec<u8> = (0..width * rows).map(|i| ((i * 7 + i / width) % 16) as u8).collect();
    encode(ColorType::Indexed, width, rows, &data, Some(&palette), Some(&trns))
}

fn rgba_sheet(width: u32, rows: u32) -> Vec<u8> {
    let data: Vec<u8> = (0..width * rows * 4).map(|i| (i * 31 % 251) as u8).collect();
    encode(ColorType::Rgba, width, rows, &data, None, None)
}

/// A content tree with `sheets` = (category, id, png, frames, dirs).
fn content(dir: &Path, sheets: &[(&str, &str, &[u8], u32, u32)]) {
    let mut entries = Vec::new();
    for (category, id, png, frames, dirs) in sheets {
        let path = dir.join("assets").join(category).join("sheets");
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join(format!("{id}.png")), png).unwrap();
        entries.push(format!(
            r#""k{id}":{{"category":"{category}","id":"{id}","fw":1.0,"fh":1.0,"dirs":{dirs},"frames":{frames},"actions":[{{"name":"站立","category":"{category}","id":"{id}","dirs":{dirs},"frames":{frames}}}]}}"#
        ));
    }
    fs::create_dir_all(dir.join("data/sprites")).unwrap();
    let json = format!(r#"{{"schema_version":1,"enemies":{{{}}}}}"#, entries.join(","));
    fs::write(dir.join(SPRITES_JSON), json).unwrap();
}

fn quiet(_: &str) {}

#[test]
fn indexed_sheet_frames_decode_to_the_client_crop() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let sheet = indexed_sheet(4100, 4);
    content(dir.path(), &[("enemies", "abc1", &sheet, 2, 2)]);
    let out = dir.path().join(SPLIT_DIR);

    // Act
    let report = split_sheets(dir.path(), &out, 2, None, &quiet).unwrap();

    // Assert
    assert_eq!((report.sheets_split, report.files_written), (1, 4));
    let decoded = client_rgba(&sheet);
    for direction in 0..2 {
        for frame in 0..2 {
            let file = fs::read(out.join(format!("enemies/abc1/{direction}_{frame}.png"))).unwrap();
            let info = png::Decoder::new(Cursor::new(&file[..])).read_info().unwrap().info().clone();
            assert_eq!(info.color_type, ColorType::Indexed, "indexed sheets stay indexed");
            let (w, h, rgba) = client_rgba(&file);
            assert_eq!((w, h), (2050, 2));
            assert_eq!(rgba, crop(&decoded, 2, 2, direction, frame), "frame {direction}_{frame}");
        }
    }
}

#[test]
fn rgba_sheet_frames_decode_to_the_client_crop() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let sheet = rgba_sheet(4098, 3);
    content(dir.path(), &[("npcs", "rgba1", &sheet, 3, 3)]);
    let out = dir.path().join(SPLIT_DIR);

    // Act
    split_sheets(dir.path(), &out, 1, None, &quiet).unwrap();

    // Assert
    let decoded = client_rgba(&sheet);
    for direction in 0..3 {
        for frame in 0..3 {
            let file = fs::read(out.join(format!("npcs/rgba1/{direction}_{frame}.png"))).unwrap();
            let (w, h, rgba) = client_rgba(&file);
            assert_eq!((w, h), (1366, 1));
            assert_eq!(rgba, crop(&decoded, 3, 3, direction, frame));
        }
    }
}

#[test]
fn index_lists_split_sheets_and_leaves_small_sheets_untouched() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let big = indexed_sheet(4100, 4);
    let small = indexed_sheet(64, 4);
    let wide = rgba_sheet(4098, 3);
    content(
        dir.path(),
        &[("enemies", "big1", &big, 2, 2), ("enemies", "small1", &small, 2, 2), ("npcs", "wide1", &wide, 3, 3)],
    );
    let out = dir.path().join(SPLIT_DIR);

    // Act
    split_sheets(dir.path(), &out, 4, None, &quiet).unwrap();

    // Assert
    let index = fs::read_to_string(out.join(INDEX_FILE)).unwrap();
    assert_eq!(index, format!("{INDEX_HEADER}\nenemies/big1 2 2 2050 2\nnpcs/wide1 3 3 1366 1\n"));
    assert!(!out.join("enemies/small1").exists());
}

#[test]
fn corrupt_sheet_is_logged_and_left_out() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let good = indexed_sheet(4100, 4);
    let mut truncated = indexed_sheet(4100, 4);
    truncated.truncate(truncated.len() / 2);
    content(dir.path(), &[("enemies", "good1", &good, 2, 2), ("enemies", "bad1", &truncated, 2, 2)]);
    let out = dir.path().join(SPLIT_DIR);
    let lines = Mutex::new(Vec::<String>::new());
    let log = |line: &str| lines.lock().unwrap().push(line.to_string());

    // Act
    let report = split_sheets(dir.path(), &out, 2, None, &log).unwrap();

    // Assert
    assert_eq!(report.sheets_split, 1);
    assert_eq!(report.failed.len(), 1);
    assert!(report.failed[0].starts_with("enemies/bad1: "));
    assert!(lines.lock().unwrap().iter().any(|l| l.contains("enemies/bad1")));
    assert!(!out.join("enemies/bad1").exists());
    let index = fs::read_to_string(out.join(INDEX_FILE)).unwrap();
    assert_eq!(index, format!("{INDEX_HEADER}\nenemies/good1 2 2 2050 2\n"));
}

#[test]
fn sheet_that_is_not_an_even_grid_is_left_out() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let sheet = indexed_sheet(4101, 4);
    content(dir.path(), &[("enemies", "odd1", &sheet, 2, 2)]);
    let out = dir.path().join(SPLIT_DIR);

    // Act
    let report = split_sheets(dir.path(), &out, 1, None, &quiet).unwrap();

    // Assert
    assert_eq!((report.sheets_split, report.failed.len()), (0, 1));
    assert_eq!(fs::read_to_string(out.join(INDEX_FILE)).unwrap(), format!("{INDEX_HEADER}\n"));
}

#[test]
fn cancel_stops_the_split_and_removes_its_output() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let sheet = indexed_sheet(4100, 4);
    content(dir.path(), &[("enemies", "abc1", &sheet, 2, 2)]);
    let out = dir.path().join(SPLIT_DIR);
    let progress = Progress::default();
    progress.cancel.store(true, Ordering::Relaxed);

    // Act
    let result = split_sheets(dir.path(), &out, 1, Some(&progress), &quiet);

    // Assert
    assert_eq!(kind_of(&result.unwrap_err()), Kind::Cancelled);
    assert!(!out.exists());
}

#[test]
fn sheet_declared_with_two_grids_is_left_out() {
    // Arrange
    let json = br#"{"enemies":{"a":{"category":"enemies","id":"x1","dirs":8,"frames":10,
        "actions":[{"category":"enemies","id":"x1","dirs":8,"frames":5},
                   {"category":"pets","id":"p1","dirs":4,"frames":6}]}}}"#;

    // Act
    let (specs, conflicts) = declared_sheets(json).unwrap();

    // Assert
    assert_eq!(
        specs,
        vec![SheetSpec { category: "pets".into(), id: "p1".into(), columns: 6, rows: 4 }]
    );
    assert_eq!(conflicts, vec!["enemies/x1".to_string()]);
}

#[test]
fn packed_indices_unpack_to_one_byte_each() {
    // Arrange: 2-bit indices 0,1,2,3 then 3,2 in the next byte.
    let row = [0b00_01_10_11, 0b11_10_00_00];
    let mut out = [0_u8; 6];

    // Act
    unpack_indices(&row, 2, &mut out).unwrap();

    // Assert
    assert_eq!(out, [0, 1, 2, 3, 3, 2]);
}

#[test]
fn optimize_version_without_sprites_does_nothing() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let progress = Progress::default();

    // Act
    let result = optimize_version(dir.path(), 1, &progress, &quiet);

    // Assert
    assert!(result.is_ok());
    assert!(!index_path(dir.path()).exists());
    assert_eq!(progress.phase(), Phase::Idle);
}
