use std::io::Cursor;
use std::sync::atomic::Ordering;

use png::{BitDepth, ColorType, Transformations};

use super::*;
use crate::error::{kind_of, Kind};

fn quiet(_: &str) {}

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

const PLTE: [u8; 12] = [0, 0, 0, 200, 10, 10, 10, 200, 10, 30, 40, 50];

/// An 8-bit indexed tile: transparent border, a few colours, one index
/// past the palette.
fn tile(seed: u8) -> Vec<u8> {
    let (width, height) = (16_u32, 8_u32);
    let data: Vec<u8> = (0..width * height)
        .map(|i| {
            let (x, y) = (i % width, i / width);
            if x == 0 || y == 0 { 0 } else { ((x + y + u32::from(seed)) % 5) as u8 }
        })
        .collect();
    encode(ColorType::Indexed, BitDepth::Eight, (width, height), &data, Some(&PLTE), Some(&[0, 128]))
}

/// Decode like the client's PNG path (`scanline.rs`): ALPHA | STRIP_16.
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

/// A reference reader: `.xmp` -> name -> one-cell `.xsp` -> RGBA.
fn read_pack(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    assert_eq!(&bytes[..4], MAP_PACK_MAGIC);
    let count = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    let mut at = 8;
    let mut table = Vec::new();
    for _ in 0..count {
        let len = usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
        let name = String::from_utf8(bytes[at + 2..at + 2 + len].to_vec()).unwrap();
        at += 2 + len;
        let offset = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        at += 8;
        table.push((name, offset, size));
    }
    table.into_iter().map(|(name, offset, size)| (name, bytes[at + offset..at + offset + size].to_vec())).collect()
}

/// A one-cell `.xsp` back to `(width, height, rgba)`.
fn decode_image(xsp: &[u8]) -> (u32, u32, Vec<u8>) {
    assert_eq!(&xsp[..4], super::super::PACK_MAGIC);
    let u = |at: usize| u32::from(u16::from_le_bytes([xsp[at], xsp[at + 1]]));
    let (width, height) = (u(4), u(6));
    assert_eq!((u(8), u(10)), (1, 1));
    let kind = xsp[12];
    let pal_len = u(13) as usize;
    let palette: Vec<[u8; 4]> = (0..pal_len).map(|i| xsp[15 + 4 * i..19 + 4 * i].try_into().unwrap()).collect();
    let mut at = 15 + 4 * pal_len;
    assert_eq!(u(at), 0, "no referenced packs");
    at += 2;
    let len = u32::from_le_bytes(xsp[at + 6..at + 10].try_into().unwrap()) as usize;
    let file = &xsp[at + 10..at + 10 + len];
    let colour = |value: &[u8]| -> [u8; 4] {
        if kind == super::super::KIND_INDEXED {
            palette.get(usize::from(value[0])).copied().unwrap_or([0, 0, 0, 255])
        } else {
            value.try_into().unwrap()
        }
    };
    let f = |at: usize| u32::from(u16::from_le_bytes([file[at], file[at + 1]]));
    let (x0, y0, w, h) = (f(6), f(8), f(10), f(12));
    let bpp = if kind == super::super::KIND_INDEXED { 1 } else { 4 };
    let bg = colour(&file[14..14 + bpp]);
    let raw_len = u32::from_le_bytes(file[14 + bpp..18 + bpp].try_into().unwrap()) as usize;
    let boxed = if raw_len == 0 { Vec::new() } else { zstd::bulk::decompress(&file[18 + bpp..], raw_len).unwrap() };
    let mut out: Vec<u8> = std::iter::repeat_n(bg, (width * height) as usize).flatten().collect();
    for y in 0..h {
        for x in 0..w {
            let source = ((y * w + x) as usize) * bpp;
            let target = (((y0 + y) * width + x0 + x) as usize) * 4;
            out[target..target + 4].copy_from_slice(&colour(&boxed[source..source + bpp]));
        }
    }
    (width, height, out)
}

fn write(dir: &Path, relative: &str, bytes: &[u8]) {
    let path = dir.join("assets").join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

#[test]
fn groups_are_image_directories_and_single_minimaps() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "tiles/七星洞/0002_f000.png", &tile(1));
    write(dir.path(), "tiles/七星洞/0001_f000.png", &tile(2));
    write(dir.path(), "img/华东/杭州城/001_f000.png", &tile(3));
    write(dir.path(), "img/华东/杭州城/城墙/001_f000.png", &tile(4));
    write(dir.path(), "img/华东/notes.txt", b"x");
    write(dir.path(), "maps/0040b32a.jpg", b"jpeg: the minimap stays a JPEG");

    // Act
    let groups = map_groups(dir.path()).unwrap();

    // Assert
    let keys: Vec<(&str, Vec<&str>)> =
        groups.iter().map(|g| (g.key.as_str(), g.files.iter().map(|f| f.0.as_str()).collect())).collect();
    assert_eq!(
        keys,
        vec![
            ("img/华东/杭州城", vec!["001_f000.png"]),
            ("img/华东/杭州城/城墙", vec!["001_f000.png"]),
            ("tiles/七星洞", vec!["0001_f000.png", "0002_f000.png"]),
        ]
    );
}

#[test]
fn packed_images_decode_to_the_client_png_pixels() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let low_depth = encode(ColorType::Indexed, BitDepth::Two, (5, 3), &[0b0001_1011, 0b0100_0000, 0b1110_0100, 0b1000_0000, 0b0001_1011, 0b0000_0000], Some(&PLTE), None);
    let rgba: Vec<u8> = (0..6 * 4 * 4).map(|i| (i * 13 % 256) as u8).collect();
    let rgba_png = encode(ColorType::Rgba, BitDepth::Eight, (6, 4), &rgba, None, None);
    let images = [("a_f000.png", tile(1)), ("b_f000.png", low_depth), ("c_f000.png", rgba_png)];
    for (name, png) in &images {
        write(dir.path(), &format!("tiles/七星洞/{name}"), png);
    }
    let out = dir.path().join(MAPS_DIR);

    // Act
    let report = convert_maps(dir.path(), &out, 2, None, &quiet).unwrap();

    // Assert
    assert_eq!((report.packs, report.images, report.failed.len()), (1, 3, 0));
    let packed = read_pack(&fs::read(map_pack_path(&out, "tiles/七星洞")).unwrap());
    assert_eq!(packed.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), ["a_f000.png", "b_f000.png", "c_f000.png"]);
    for ((name, png), (_, xsp)) in images.iter().zip(&packed) {
        assert_eq!(decode_image(xsp), client_rgba(png), "{name}");
    }
    let list = fs::read_to_string(out.join(super::super::INDEX_FILE)).unwrap();
    assert_eq!(list, format!("{MAPS_INDEX_HEADER}\ntiles/七星洞\n"));
}

#[test]
fn a_bad_image_is_left_out_of_its_pack_and_a_bad_pack_out_of_the_list() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "tiles/a/good.png", &tile(1));
    write(dir.path(), "tiles/a/bad.png", b"not a png");
    write(dir.path(), "img/b/bad.png", b"not a png either");
    let out = dir.path().join(MAPS_DIR);

    // Act
    let report = convert_maps(dir.path(), &out, 1, None, &quiet).unwrap();

    // Assert
    assert_eq!((report.packs, report.images), (1, 1));
    assert_eq!(report.failed.len(), 3, "{:?}", report.failed);
    assert!(report.failed.iter().any(|f| f.starts_with("tiles/a/bad.png: ")));
    let packed = read_pack(&fs::read(map_pack_path(&out, "tiles/a")).unwrap());
    assert_eq!(packed.len(), 1);
    assert!(!map_pack_path(&out, "img/b").exists());
    let list = fs::read_to_string(out.join(super::super::INDEX_FILE)).unwrap();
    assert_eq!(list, format!("{MAPS_INDEX_HEADER}\ntiles/a\n"));
}

#[test]
fn cancel_stops_the_packing_and_removes_its_output() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "tiles/a/good.png", &tile(1));
    let out = dir.path().join(MAPS_DIR);
    let progress = Progress::default();
    progress.cancel.store(true, Ordering::Relaxed);

    // Act
    let result = convert_maps(dir.path(), &out, 1, Some(&progress), &quiet);

    // Assert
    assert_eq!(kind_of(&result.unwrap_err()), Kind::Cancelled);
    assert!(!out.exists());
}

#[test]
fn optimize_missing_redoes_only_the_missing_map_packs() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let content = dir.path().join(crate::launch::CONTENT_SUBDIR);
    write(&content, "tiles/a/good.png", &tile(1));
    let progress = Progress::default();
    super::super::optimize_version(dir.path(), 1, &progress, &quiet).unwrap();
    let first = fs::metadata(maps_index_path(dir.path())).unwrap().modified().unwrap();
    let missing_before = super::super::missing_steps(dir.path());
    fs::remove_dir_all(content.join(MAPS_DIR)).unwrap();

    // Act
    let missing = super::super::missing_steps(dir.path());
    super::super::optimize_missing(dir.path(), 1, &progress, &quiet).unwrap();

    // Assert
    assert!(!missing_before && missing);
    assert!(maps_index_path(dir.path()).is_file());
    assert!(map_pack_path(&content.join(MAPS_DIR), "tiles/a").is_file());
    assert!(fs::metadata(maps_index_path(dir.path())).unwrap().modified().unwrap() >= first);
    assert!(!super::super::missing_steps(dir.path()));
}

#[test]
fn a_cancel_during_the_install_step_cancels_the_install_and_leaves_no_packs() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let content = dir.path().join(crate::launch::CONTENT_SUBDIR);
    write(&content, "tiles/a/good.png", &tile(1));
    let progress = Progress::default();
    progress.cancel.store(true, Ordering::Relaxed);

    // Act
    let result = super::super::optimize_version(dir.path(), 1, &progress, &quiet);

    // Assert
    assert_eq!(kind_of(&result.unwrap_err()), Kind::Cancelled);
    assert!(!content.join(MAPS_DIR).exists());
    assert_eq!(progress.phase(), crate::progress::Phase::Optimizing);
}
