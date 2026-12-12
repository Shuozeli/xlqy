use std::io::Cursor;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Mutex;

use png::{BitDepth, ColorType, Transformations};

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
                for pixel in row.data()[..width as usize * 2].chunks_exact(2) {
                    out.extend_from_slice(&[pixel[0], pixel[0], pixel[0], pixel[1]]);
                }
            }
            other => panic!("unexpected client layout {other:?}"),
        }
    }
    (width, height, out)
}

/// `crop.rs`: the RGBA of cell (`row`, `column`) of a decoded sheet.
fn crop(sheet: &(u32, u32, Vec<u8>), cell_w: u32, cell_h: u32, row: u32, column: u32) -> Vec<u8> {
    let (width, _, rgba) = sheet;
    let mut out = Vec::new();
    for y in row * cell_h..(row + 1) * cell_h {
        let start = (y * width + column * cell_w) as usize * 4;
        out.extend_from_slice(&rgba[start..start + cell_w as usize * 4]);
    }
    out
}

/// A reference XSF reader: an `.xsp` pack back to full-cell RGBA.
struct Index {
    cell_w: u32,
    cell_h: u32,
    columns: u32,
    rows: u32,
    kind: u8,
    palette: Vec<[u8; 4]>,
    refs: Vec<String>,
    /// (pack, offset, len) per cell.
    cells: Vec<(u16, u32, u32)>,
    blobs: Vec<u8>,
}

fn read_index(bytes: &[u8]) -> Index {
    assert_eq!(&bytes[..4], PACK_MAGIC);
    let u = |at: usize| u32::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
    let (cell_w, cell_h, columns, rows) = (u(4), u(6), u(8), u(10));
    let kind = bytes[12];
    let pal_len = u(13) as usize;
    let mut at = 15;
    let palette = (0..pal_len).map(|i| bytes[at + 4 * i..at + 4 * i + 4].try_into().unwrap()).collect();
    at += 4 * pal_len;
    let ref_count = u(at) as usize;
    at += 2;
    let mut refs = Vec::new();
    for _ in 0..ref_count {
        let len = u(at) as usize;
        refs.push(String::from_utf8(bytes[at + 2..at + 2 + len].to_vec()).unwrap());
        at += 2 + len;
    }
    let cells = (0..(columns * rows) as usize)
        .map(|i| {
            let e = &bytes[at + 10 * i..at + 10 * i + 10];
            (
                u16::from_le_bytes([e[0], e[1]]),
                u32::from_le_bytes(e[2..6].try_into().unwrap()),
                u32::from_le_bytes(e[6..10].try_into().unwrap()),
            )
        })
        .collect();
    at += 10 * (columns * rows) as usize;
    Index { cell_w, cell_h, columns, rows, kind, palette, refs, cells, blobs: bytes[at..].to_vec() }
}

fn pack(out: &Path, sheet: &str) -> Index {
    read_index(&fs::read(sheet_pack_path(out, sheet)).unwrap())
}

/// The frame bytes of cell (`row`, `column`), from this pack or the one it
/// references.
fn frame_bytes(out: &Path, index: &Index, row: u32, column: u32) -> Vec<u8> {
    let (which, offset, len) = index.cells[(row * index.columns + column) as usize];
    let blobs = if which == 0 { index.blobs.clone() } else { pack(out, &index.refs[usize::from(which) - 1]).blobs };
    blobs[offset as usize..(offset + len) as usize].to_vec()
}

fn decode_frame(index: &Index, file: &[u8]) -> Vec<u8> {
    assert_eq!(&file[..4], FRAME_MAGIC);
    assert_eq!((file[4], file[5]), (index.kind, 0));
    let u = |at: usize| u32::from(u16::from_le_bytes([file[at], file[at + 1]]));
    let (x0, y0, w, h) = (u(6), u(8), u(10), u(12));
    let colour = |value: &[u8]| -> [u8; 4] {
        if index.kind == KIND_INDEXED {
            index.palette.get(usize::from(value[0])).copied().unwrap_or([0, 0, 0, 255])
        } else {
            value.try_into().unwrap()
        }
    };
    let bpp = if index.kind == KIND_INDEXED { 1 } else { 4 };
    let bg = colour(&file[14..14 + bpp]);
    let at = 14 + bpp;
    let raw_len = u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
    let boxed = zstd::bulk::decompress(&file[at + 4..], raw_len).unwrap();
    assert_eq!(boxed.len(), (w * h) as usize * bpp);
    let mut out: Vec<u8> = std::iter::repeat_n(bg, (index.cell_w * index.cell_h) as usize).flatten().collect();
    for y in 0..h {
        for x in 0..w {
            let source = ((y * w + x) as usize) * bpp;
            let target = (((y0 + y) * index.cell_w + x0 + x) as usize) * 4;
            out[target..target + 4].copy_from_slice(&colour(&boxed[source..source + bpp]));
        }
    }
    out
}

fn frame(out: &Path, index: &Index, row: u32, column: u32) -> Vec<u8> {
    decode_frame(index, &frame_bytes(out, index, row, column))
}

fn encode(color: ColorType, depth: BitDepth, size: (u32, u32), data: &[u8], plte: Option<&[u8]>, trns: Option<&[u8]>) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, size.0, size.1);
        encoder.set_color(color);
        encoder.set_depth(depth);
        if let Some(plte) = plte {
            encoder.set_palette(plte.to_vec());
        }
        if let Some(trns) = trns {
            encoder.set_trns(trns.to_vec());
        }
        encoder.write_header().unwrap().write_image_data(data).unwrap();
    }
    bytes
}

const PLTE: [u8; 18] = [0, 0, 0, 200, 10, 10, 10, 200, 10, 30, 40, 50, 1, 2, 3, 9, 9, 9];

/// 8-bit indexed with a tRNS shorter than the palette: index 0 transparent,
/// a 2-pixel mark per cell, a transparent cell and a duplicate cell.
fn indexed_sheet(cell_w: u32, cell_h: u32, columns: u32, rows: u32) -> Vec<u8> {
    let (width, height) = (cell_w * columns, cell_h * rows);
    let mut data = vec![0_u8; (width * height) as usize];
    for row in 0..rows {
        for column in 0..columns {
            let cell = row * columns + column;
            if cell == 1 {
                continue; // empty frame
            }
            let mark = if cell == 2 { 0 } else { cell }; // cell 2 duplicates cell 0
            let (x, y) = (column * cell_w + 1 + mark % (cell_w - 2), row * cell_h + 1);
            data[(y * width + x) as usize] = (1 + mark % 5) as u8;
            data[((y + 1) * width + x + 1) as usize] = 3;
        }
    }
    encode(ColorType::Indexed, BitDepth::Eight, (width, height), &data, Some(&PLTE), Some(&[0, 128, 255]))
}

/// A content tree: `actors` = (category, id, png, frames, dirs) and
/// `mounts` = (static sheet path, png, frame_width, frame_height).
fn content(dir: &Path, actors: &[(&str, &str, &[u8], u32, u32)], mounts: &[(&str, &[u8], u32, u32)]) {
    let mut entries = Vec::new();
    for (category, id, png, frames, dirs) in actors {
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
    let mut visuals = Vec::new();
    for (sheet, png, fw, fh) in mounts {
        let relative = sheets::static_path(sheet).unwrap();
        let path = dir.join("assets").join(&relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, png).unwrap();
        visuals.push(format!(r#"{{"sheet":"{sheet}","frame_width":{fw},"frame_height":{fh},"directions":1}}"#));
    }
    fs::create_dir_all(dir.join("data/items")).unwrap();
    fs::write(dir.join(sheets::MOUNTS_JSON), format!(r#"{{"visuals":{{"a":[{}]}}}}"#, visuals.join(","))).unwrap();
}

fn quiet(_: &str) {}

fn assert_round_trip(out: &Path, sheet: &str, png: &[u8]) -> Index {
    let index = pack(out, sheet);
    let decoded = client_rgba(png);
    for row in 0..index.rows {
        for column in 0..index.columns {
            assert_eq!(
                frame(out, &index, row, column),
                crop(&decoded, index.cell_w, index.cell_h, row, column),
                "{sheet} cell {row}/{column}"
            );
        }
    }
    index
}

#[test]
fn indexed_sheet_with_short_trns_decodes_to_the_client_crop() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let sheet = indexed_sheet(6, 5, 3, 2);
    content(dir.path(), &[("enemies", "abc1", &sheet, 3, 2)], &[]);
    let out = dir.path().join(XSF_DIR);

    // Act
    let report = convert_sheets(dir.path(), &out, 2, None, &quiet).unwrap();

    // Assert
    assert_eq!((report.sheets_converted, report.frames), (1, 6));
    let index = assert_round_trip(&out, "enemies/sheets/abc1.png", &sheet);
    assert_eq!((index.kind, index.palette.len()), (KIND_INDEXED, 6));
    assert_eq!(index.palette[1], [200, 10, 10, 128]);
    assert_eq!(index.palette[5], [9, 9, 9, 255]);
}

#[test]
fn low_bit_depth_indexed_sheet_decodes_to_the_client_crop() {
    // Arrange: 2-bit indices, 4 x 2 cells of 5 x 3, index past PLTE included.
    let dir = tempfile::tempdir().unwrap();
    let (width, height) = (20_u32, 6_u32);
    let indices: Vec<u8> = (0..width * height).map(|i| ((i * 7 + i / 5) % 4) as u8).collect();
    let mut packed = Vec::new();
    for row in indices.chunks(width as usize) {
        for four in row.chunks(4) {
            packed.push(four.iter().enumerate().fold(0_u8, |b, (k, &v)| b | (v << (6 - 2 * k))));
        }
    }
    let sheet = encode(ColorType::Indexed, BitDepth::Two, (width, height), &packed, Some(&PLTE[..9]), Some(&[0]));
    content(dir.path(), &[("npcs", "low2", &sheet, 4, 2)], &[]);
    let out = dir.path().join(XSF_DIR);

    // Act
    convert_sheets(dir.path(), &out, 1, None, &quiet).unwrap();

    // Assert
    let index = assert_round_trip(&out, "npcs/sheets/low2.png", &sheet);
    assert_eq!(index.palette.len(), 3, "index 3 is past PLTE: opaque black");
}

#[test]
fn rgba_and_gray_alpha_sheets_decode_to_the_client_crop() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let rgba: Vec<u8> = (0..12 * 4 * 4).map(|i| if i % 4 == 3 && i % 24 < 12 { 0 } else { (i * 31 % 251) as u8 }).collect();
    let rgba = encode(ColorType::Rgba, BitDepth::Eight, (12, 4), &rgba, None, None);
    let gray: Vec<u8> = (0..8 * 4 * 2).map(|i| (i * 13 % 7) as u8).collect();
    let gray = encode(ColorType::GrayscaleAlpha, BitDepth::Eight, (8, 4), &gray, None, None);
    content(
        dir.path(),
        &[("pets", "rgba1", &rgba, 3, 2)],
        &[("/static/mounts/sheets/坐骑_ga.png", &gray, 4, 2)],
    );
    let out = dir.path().join(XSF_DIR);

    // Act
    let report = convert_sheets(dir.path(), &out, 2, None, &quiet).unwrap();

    // Assert
    assert_eq!(report.sheets_converted, 2, "{:?}", report.failed);
    let index = assert_round_trip(&out, "pets/sheets/rgba1.png", &rgba);
    assert_eq!((index.kind, index.palette.len()), (KIND_RGBA, 0));
    let index = assert_round_trip(&out, "mounts/sheets/坐骑_ga.png", &gray);
    assert_eq!((index.cell_w, index.cell_h, index.columns, index.rows), (4, 2, 2, 2));
}

#[test]
fn identical_cells_share_one_frame_file_across_sheets() {
    // Arrange: cell 2 repeats cell 0; the second sheet has the same indices
    // with another palette.
    let dir = tempfile::tempdir().unwrap();
    let first = indexed_sheet(6, 5, 3, 2);
    let mut other_plte = PLTE;
    other_plte[3] = 77;
    let second = {
        let decoded = png::Decoder::new(Cursor::new(&first[..]));
        let mut reader = decoded.read_info().unwrap();
        let mut data = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut data).unwrap();
        encode(ColorType::Indexed, BitDepth::Eight, (18, 10), &data, Some(&other_plte), Some(&[0, 128, 255]))
    };
    content(dir.path(), &[("enemies", "one1", &first, 3, 2), ("enemies", "two2", &second, 3, 2)], &[]);
    let out = dir.path().join(XSF_DIR);

    // Act
    // One worker: the first sheet then owns every shared frame.
    let report = convert_sheets(dir.path(), &out, 1, None, &quiet).unwrap();

    // Assert
    let a = pack(&out, "enemies/sheets/one1.png");
    let b = pack(&out, "enemies/sheets/two2.png");
    assert_eq!(a.cells[0].1, a.cells[2].1, "cell 2 repeats cell 0 within the sheet");
    assert_eq!(a.cells[0].0, a.cells[2].0);
    let (owner, other) = if a.refs.is_empty() { (&a, &b) } else { (&b, &a) };
    assert!(owner.refs.is_empty());
    assert_eq!(other.refs.len(), 1, "frames hold no palette: one pack points at the other");
    assert!(other.blobs.is_empty());
    assert!(other.cells.iter().all(|c| c.0 == 1));
    assert_eq!((report.frames, report.unique_frames), (12, 5));
    assert_eq!(report.bytes_written, (fs::metadata(sheet_pack_path(&out, "enemies/sheets/one1.png")).unwrap().len() + fs::metadata(sheet_pack_path(&out, "enemies/sheets/two2.png")).unwrap().len()));
    assert_round_trip(&out, "enemies/sheets/one1.png", &first);
    assert_round_trip(&out, "enemies/sheets/two2.png", &second);
}

#[test]
fn sheets_converted_at_once_may_point_at_each_other() {
    // Arrange: with several workers each sheet can be the first to place
    // some of the shared frames, so both packs may hold references.
    let first = indexed_sheet(6, 5, 3, 2);
    for _ in 0..50 {
        let dir = tempfile::tempdir().unwrap();
        content(dir.path(), &[("enemies", "one1", &first, 3, 2), ("enemies", "two2", &first, 3, 2)], &[]);
        let out = dir.path().join(XSF_DIR);

        // Act
        let report = convert_sheets(dir.path(), &out, 4, None, &quiet).unwrap();

        // Assert: whoever owns a frame, it is stored once and both decode.
        assert_eq!((report.sheets_converted, report.frames, report.unique_frames), (2, 12, 5));
        assert_round_trip(&out, "enemies/sheets/one1.png", &first);
        assert_round_trip(&out, "enemies/sheets/two2.png", &first);
    }
}

#[test]
fn empty_frame_has_an_empty_box() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let sheet = indexed_sheet(6, 5, 3, 2);
    content(dir.path(), &[("enemies", "abc1", &sheet, 3, 2)], &[]);
    let out = dir.path().join(XSF_DIR);

    // Act
    convert_sheets(dir.path(), &out, 1, None, &quiet).unwrap();

    // Assert
    let index = pack(&out, "enemies/sheets/abc1.png");
    let file = frame_bytes(&out, &index, 0, 1);
    assert_eq!(&file[6..14], &[0; 8], "x0, y0, w, h");
    assert_eq!((file[14], &file[15..19]), (0, &[0_u8; 4][..]), "background index 0, raw_len 0");
    assert_eq!(frame(&out, &index, 0, 1), vec![0; 6 * 5 * 4]);
}

#[test]
fn list_names_converted_sheets_and_uneven_grid_is_left_out() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let even = indexed_sheet(6, 5, 3, 2);
    content(
        dir.path(),
        &[("enemies", "even1", &even, 3, 2), ("npcs", "odd1", &even, 4, 2)],
        &[("/static/mounts/sheets/m1.png", &even, 6, 5)],
    );
    let out = dir.path().join(XSF_DIR);

    // Act
    let report = convert_sheets(dir.path(), &out, 2, None, &quiet).unwrap();

    // Assert
    let list = fs::read_to_string(out.join(INDEX_FILE)).unwrap();
    assert_eq!(list, format!("{INDEX_HEADER}\nenemies/sheets/even1.png\nmounts/sheets/m1.png\n"));
    assert_eq!(report.failed.len(), 1);
    assert!(report.failed[0].starts_with("npcs/sheets/odd1.png: "), "{:?}", report.failed);
    assert!(!sheet_pack_path(&out, "npcs/sheets/odd1.png").exists());
}

#[test]
fn corrupt_sheet_is_logged_and_left_out() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let good = indexed_sheet(6, 5, 3, 2);
    let mut truncated = indexed_sheet(60, 50, 3, 2);
    truncated.truncate(truncated.len() / 2);
    content(dir.path(), &[("enemies", "good1", &good, 3, 2), ("enemies", "bad1", &truncated, 3, 2)], &[]);
    let out = dir.path().join(XSF_DIR);
    let lines = Mutex::new(Vec::<String>::new());
    let log = |line: &str| lines.lock().unwrap().push(line.to_string());

    // Act
    let report = convert_sheets(dir.path(), &out, 2, None, &log).unwrap();

    // Assert
    assert_eq!(report.sheets_converted, 1);
    assert!(report.failed[0].starts_with("enemies/sheets/bad1.png: "));
    assert!(lines.lock().unwrap().iter().any(|l| l.contains("enemies/sheets/bad1.png")));
    assert!(!sheet_pack_path(&out, "enemies/sheets/bad1.png").exists());
    let list = fs::read_to_string(out.join(INDEX_FILE)).unwrap();
    assert_eq!(list, format!("{INDEX_HEADER}\nenemies/sheets/good1.png\n"));
}

#[test]
fn cancel_stops_the_conversion_and_removes_its_output() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let sheet = indexed_sheet(6, 5, 3, 2);
    content(dir.path(), &[("enemies", "abc1", &sheet, 3, 2)], &[]);
    let out = dir.path().join(XSF_DIR);
    let progress = Progress::default();
    progress.cancel.store(true, Ordering::Relaxed);

    // Act
    let result = convert_sheets(dir.path(), &out, 1, Some(&progress), &quiet);

    // Assert
    assert_eq!(kind_of(&result.unwrap_err()), Kind::Cancelled);
    assert!(!out.exists());
}

#[test]
fn sheet_declared_with_two_grids_is_left_out() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("data/sprites")).unwrap();
    fs::write(
        dir.path().join(SPRITES_JSON),
        br#"{"enemies":{"a":{"category":"enemies","id":"x1","dirs":8,"frames":10,
        "actions":[{"category":"enemies","id":"x1","dirs":8,"frames":5},
                   {"category":"pets","id":"p1","dirs":4,"frames":6}]}}}"#,
    )
    .unwrap();
    fs::create_dir_all(dir.path().join("assets/player")).unwrap();
    fs::write(
        dir.path().join(sheets::PLAYER_MANIFEST),
        r#"{"cloth_effects":{"1":{"sheet":"/static/player/effects/clothes-001.png","frame_width":300,"frame_height":400}},
           "variants":{"v":{"layers":{"sheet":"/static/player/v/stand.png","cell_width":41,"cell_height":95}}}}"#,
    )
    .unwrap();

    // Act
    let (specs, notes) = declared_sheets(dir.path()).unwrap();

    // Assert
    assert_eq!(
        specs,
        vec![
            SheetSpec { path: "pets/sheets/p1.png".into(), grid: Grid::Counts { columns: 6, rows: 4 } },
            SheetSpec {
                path: "player/effects/clothes-001.png".into(),
                grid: Grid::Cell { width: 300, height: 400 }
            },
        ]
    );
    assert_eq!(notes, vec!["enemies/sheets/x1.png is declared with two grids".to_string()]);
}

#[test]
fn static_sheet_paths_map_like_the_client() {
    // Arrange
    let inputs = ["/static/mounts/sheets/a.png", "/assets/x/b.png", "/png/source/image/c.png", "/other/d.png", "/static/../e.png", "/static/f.jpg"];

    // Act
    let mapped: Vec<Option<String>> = inputs.iter().map(|p| sheets::static_path(p)).collect();

    // Assert
    assert_eq!(
        mapped,
        vec![Some("mounts/sheets/a.png".into()), Some("x/b.png".into()), Some("img/c.png".into()), None, None, None]
    );
}

#[test]
fn optimize_version_removes_a_legacy_split_and_needs_sprites() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let split = dir.path().join(CONTENT_SUBDIR).join(LEGACY_SPLIT_DIR).join("enemies/abc1");
    fs::create_dir_all(&split).unwrap();
    fs::write(split.join("0_0.png"), b"png").unwrap();
    let progress = Progress::default();

    // Act
    let result = optimize_version(dir.path(), 1, &progress, &quiet);

    // Assert
    assert!(result.is_ok());
    assert!(!dir.path().join(CONTENT_SUBDIR).join(LEGACY_SPLIT_DIR).exists());
    assert!(!index_path(dir.path()).exists());
    assert_eq!(progress.phase(), Phase::Idle);
}

#[test]
fn sheet_sharing_frames_with_a_failed_sheet_is_left_out() {
    // Arrange: both sheets have the same first direction row; the larger one
    // (converted first) then breaks in its noisy second row, after the
    // smaller one's identical cells were already found in it.
    let dir = tempfile::tempdir().unwrap();
    let (cell_w, cell_h) = (60_u32, 50_u32);
    let (width, height) = (cell_w * 3, cell_h * 2);
    let mut seed = 7_u32;
    let mut first_row = vec![0_u8; (width * cell_h) as usize];
    for (i, v) in first_row.iter_mut().enumerate() {
        if i % 7 == 0 {
            *v = (i % 5) as u8 + 1;
        }
    }
    let mut noisy = first_row.clone();
    noisy.extend((0..width * cell_h).map(|_| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        ((seed >> 16) % 6) as u8
    }));
    let mut quiet_rows = first_row.clone();
    quiet_rows.extend(std::iter::repeat_n(0_u8, (width * cell_h) as usize));
    let mut broken = encode(ColorType::Indexed, BitDepth::Eight, (width, height), &noisy, Some(&PLTE), Some(&[0]));
    broken.truncate(broken.len() * 3 / 4);
    let good = encode(ColorType::Indexed, BitDepth::Eight, (width, height), &quiet_rows, Some(&PLTE), Some(&[0]));
    assert!(broken.len() > good.len());
    content(dir.path(), &[("enemies", "broken1", &broken, 3, 2), ("enemies", "good1", &good, 3, 2)], &[]);
    let out = dir.path().join(XSF_DIR);

    // Act
    let report = convert_sheets(dir.path(), &out, 1, None, &quiet).unwrap();

    // Assert
    assert_eq!(report.sheets_converted, 0, "{:?}", report.failed);
    assert_eq!(report.failed.len(), 2);
    assert!(report.failed.iter().any(|l| l.starts_with("enemies/sheets/good1.png: shares frames")));
    assert!(!sheet_pack_path(&out, "enemies/sheets/good1.png").exists());
    assert_eq!(fs::read_to_string(out.join(INDEX_FILE)).unwrap(), format!("{INDEX_HEADER}\n"));
}
