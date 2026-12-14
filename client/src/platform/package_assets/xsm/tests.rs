use super::*;
use crate::package_assets::frames::DecodedSheet;

const PALETTE: [u8; 12] = [0, 0, 0, 250, 10, 20, 30, 240, 50, 90, 80, 70];
const TRNS: [u8; 3] = [0, 255, 128];

fn indexed_png(width: u32, height: u32, indices: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_palette(PALETTE.to_vec());
        encoder.set_trns(TRNS.to_vec());
        encoder.write_header().unwrap().write_image_data(indices).unwrap();
    }
    bytes
}

/// A 9 x 6 image: transparent (index 0) around a block of marks, with one
/// index past the palette (opaque black on the PNG path too).
fn image_indices() -> (u32, u32, Vec<u8>) {
    let (width, height) = (9_u32, 6_u32);
    let indices = (0..width * height)
        .map(|i| {
            let (x, y) = (i % width, i / width);
            if (2..7).contains(&x) && (1..5).contains(&y) {
                ((x + y * 2) % 5) as u8
            } else {
                0
            }
        })
        .collect();
    (width, height, indices)
}

/// The launcher's one-cell pack of an image (`xsf/encode.rs` +
/// `xsf/maps.rs`), with ruzstd's encoder: background `bg`, box = bounding
/// box of the other pixels; `bpp` 1 (indexed, palette) or 4 (RGBA).
fn image_pack(width: u32, height: u32, pixels: &[u8], bpp: usize, bg: &[u8]) -> Vec<u8> {
    let at = |x: u32, y: u32| &pixels[(y * width + x) as usize * bpp..][..bpp];
    let (mut x0, mut y0, mut x1, mut y1) = (width, height, 0, 0);
    for y in 0..height {
        for x in 0..width {
            if at(x, y) != bg {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    if x1 == 0 {
        (x0, y0) = (0, 0);
    }
    let (w, h) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
    let boxed: Vec<u8> = (y0..y0 + h).flat_map(|y| (x0..x0 + w).flat_map(move |x| at(x, y).to_vec())).collect();
    let kind = if bpp == 1 { 1 } else { 4 };
    let mut frame = b"XSF1".to_vec();
    frame.extend_from_slice(&[kind, 0]);
    for v in [x0, y0, w, h] {
        frame.extend_from_slice(&(v as u16).to_le_bytes());
    }
    frame.extend_from_slice(bg);
    frame.extend_from_slice(&(boxed.len() as u32).to_le_bytes());
    if !boxed.is_empty() {
        frame.extend(ruzstd::encoding::compress_to_vec(&boxed[..], ruzstd::encoding::CompressionLevel::Fastest));
    }
    let mut pack = b"XSP1".to_vec();
    for v in [width as u16, height as u16, 1, 1] {
        pack.extend_from_slice(&v.to_le_bytes());
    }
    pack.push(kind);
    if bpp == 1 {
        // PLTE + tRNS as png's ALPHA transform expands them: entries past
        // tRNS are opaque.
        let entries = PALETTE.len() / 3;
        pack.extend_from_slice(&(entries as u16).to_le_bytes());
        for i in 0..entries {
            let alpha = TRNS.get(i).copied().unwrap_or(255);
            pack.extend_from_slice(&[PALETTE[3 * i], PALETTE[3 * i + 1], PALETTE[3 * i + 2], alpha]);
        }
    } else {
        pack.extend_from_slice(&0_u16.to_le_bytes());
    }
    pack.extend_from_slice(&0_u16.to_le_bytes());
    pack.extend_from_slice(&0_u16.to_le_bytes());
    pack.extend_from_slice(&0_u32.to_le_bytes());
    pack.extend_from_slice(&(frame.len() as u32).to_le_bytes());
    pack.extend(frame);
    pack
}

/// An `.xmp` of named images (sorted by the caller).
fn map_pack(images: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = b"XMP1".to_vec();
    out.extend_from_slice(&(images.len() as u32).to_le_bytes());
    let mut offset = 0_u32;
    for (name, image) in images {
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&(image.len() as u32).to_le_bytes());
        offset += image.len() as u32;
    }
    for (_, image) in images {
        out.extend_from_slice(image);
    }
    out
}

/// The client's PNG path decode (`DecodedSheet`) as a raw frame.
fn png_raw(png: &[u8]) -> Vec<u8> {
    DecodedSheet::decode(png).unwrap().into_raw_frame()
}

#[test]
fn list_locates_the_pack_of_an_image_directory() {
    // Arrange
    let list = XsmList::parse("xlqy-xsm 1\ntiles/七星洞\nimg/华东/杭州城\n../x\n").unwrap();

    // Act
    let found = [
        list.locate("tiles/七星洞/0085_f000.png"),
        list.locate("img/华东/杭州城/001_f000.png"),
        list.locate("maps/0040b32a.jpg"),
        list.locate("img/华东/杭州城/城墙/001_f000.png"),
        list.locate("tiles/七星洞/../a.png"),
        list.locate("tiles/七星洞/0085_f000.jpg"),
    ];

    // Assert
    assert_eq!(list.len(), 2);
    assert_eq!(found[0], Some(("xsm/tiles/七星洞.xmp".to_owned(), "0085_f000.png")));
    assert_eq!(found[1], Some(("xsm/img/华东/杭州城.xmp".to_owned(), "001_f000.png")));
    assert_eq!(&found[2..], &[None, None, None, None]);
}

#[test]
fn list_of_another_format_is_ignored() {
    // Act
    let parsed = [XsmList::parse("xlqy-xsm 2\ntiles/a\n"), XsmList::parse("xlqy-xsf 2\ntiles/a\n"), XsmList::parse("")];

    // Assert
    assert_eq!(parsed, [None, None, None]);
}

#[test]
fn packed_indexed_image_decodes_to_the_png_path_pixels() {
    // Arrange
    let (width, height, indices) = image_indices();
    let png = indexed_png(width, height, &indices);
    let bytes = map_pack(&[("a.png", vec![1, 2, 3]), ("b.png", image_pack(width, height, &indices, 1, &[0]))]);
    let pack = MapPack::parse(&bytes).unwrap();

    // Act
    let decoded = ImageDecoder::decode(pack.image(&bytes, "b.png").unwrap()).unwrap();

    // Assert
    assert_eq!(pack.len(), 2);
    assert_eq!(decoded, png_raw(&png));
}

#[test]
fn decoding_in_small_steps_gives_the_same_frame() {
    // Arrange
    let (width, height, indices) = image_indices();
    let image = image_pack(width, height, &indices, 1, &[0]);
    let mut decoder = ImageDecoder::new(&image).unwrap();

    // Act
    let mut steps = 1;
    while !decoder.step(3).unwrap() {
        steps += 1;
    }

    // Assert
    assert!(steps > 5, "{steps} steps");
    assert_eq!(decoder.finish().unwrap(), ImageDecoder::decode(&image).unwrap());
}

#[test]
fn packed_rgba_image_decodes_to_its_pixels() {
    // Arrange
    let rgba: Vec<u8> = (0..4 * 3 * 4).map(|i| if i % 4 == 3 { 255 } else { (i * 7) as u8 }).collect();
    let image = image_pack(4, 3, &rgba, 4, &rgba[..4]);

    // Act
    let decoded = ImageDecoder::decode(&image).unwrap();

    // Assert
    assert_eq!(raw::decode(&decoded), Some((4, 3, &rgba[..])));
}

#[test]
fn an_image_without_a_box_is_its_background() {
    // Arrange
    let image = image_pack(3, 2, &[0; 6], 1, &[0]);

    // Act
    let decoded = ImageDecoder::decode(&image).unwrap();

    // Assert
    assert_eq!(raw::decode(&decoded).unwrap().2, [0, 0, 0, 0].repeat(6));
}

#[test]
fn missing_entries_and_damaged_files_are_misses() {
    // Arrange
    let (width, height, indices) = image_indices();
    let image = image_pack(width, height, &indices, 1, &[0]);
    let bytes = map_pack(&[("b.png", image.clone())]);
    let unsorted = map_pack(&[("b.png", image.clone()), ("a.png", image.clone())]);
    let truncated_pack = &bytes[..bytes.len() - 1];
    let mut damaged = image.clone();
    let last = damaged.len() - 2;
    damaged[last] ^= 0xff;
    damaged.truncate(damaged.len() - 1);

    // Act
    let pack = MapPack::parse(&bytes).unwrap();
    let results = (
        pack.image(&bytes, "a.png").is_none(),
        MapPack::parse(&unsorted).is_err(),
        MapPack::parse(truncated_pack).is_err(),
        MapPack::parse(b"XSP1\0\0\0\0").is_err(),
        ImageDecoder::decode(&damaged).is_err(),
        ImageDecoder::decode(&image[..20]).is_err(),
    );

    // Assert
    assert_eq!(results, (true, true, true, true, true, true));
}
