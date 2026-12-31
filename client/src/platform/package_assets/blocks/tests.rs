use super::*;

fn zstd(raw: &[u8]) -> Vec<u8> {
    use ruzstd::encoding::{compress_to_vec, CompressionLevel};
    compress_to_vec(raw, CompressionLevel::Fastest)
}

/// Two frames of 10x9: an 8x4 box in two chunks, and an empty one.
fn file() -> Vec<u8> {
    let chunks = [zstd(&[1; 20]), zstd(&[2; 12])];
    let mut body = Vec::new();
    for chunk in chunks {
        body.extend((chunk.len() as u32).to_le_bytes());
        body.extend(chunk);
    }
    let mut file = MAGIC.to_vec();
    for side in [2_u16, 1, 10, 9, 3, 2, 8, 4] {
        file.extend(side.to_le_bytes());
    }
    file.extend(0_u32.to_le_bytes());
    file.extend((body.len() as u32).to_le_bytes());
    file.extend([0; ENTRY]);
    file.extend(body);
    file
}

#[test]
fn a_frame_is_unpacked_chunk_by_chunk() {
    // Arrange
    let mut decoder = BlockDecoder::new(&file(), 0, 0).unwrap();

    // Act
    let steps = [decoder.step(), decoder.step()];
    let mut bytes = decoder.finish();
    let kept = split_off(&mut bytes);

    // Assert
    assert_eq!(steps, [Ok(false), Ok(true)]);
    let expected = KeptBox {
        x: 3,
        y: 2,
        width: 8,
        height: 4,
        full_width: 10,
        full_height: 9,
    };
    assert_eq!(kept, Some(expected));
    assert_eq!(bytes, [vec![1; 20], vec![2; 12]].concat());
}

#[test]
fn an_empty_frame_is_one_clear_block() {
    // Act
    let mut bytes = BlockDecoder::decode(&file(), 1, 0).unwrap();
    let kept = split_off(&mut bytes).unwrap();

    // Assert
    assert_eq!((kept.width, kept.height), (4, 4));
    assert_eq!(bytes, CLEAR);
}

#[test]
fn a_frame_outside_the_grid_or_a_damaged_file_is_refused() {
    // Arrange
    let whole = file();
    let mut damaged = whole.clone();
    let last = HEADER + 2 * ENTRY + 4;
    damaged[last] ^= 0xff;

    // Act
    let found = [
        BlockDecoder::decode(&whole, 2, 0),
        BlockDecoder::decode(&whole, 0, 1),
        BlockDecoder::decode(&whole[..whole.len() - 1], 0, 0),
        BlockDecoder::decode(&damaged, 0, 0),
        BlockDecoder::decode(b"RIFF", 0, 0),
    ];

    // Assert
    assert_eq!(found, [None, None, None, None, None]);
}

#[test]
fn other_bytes_stay_as_they_are() {
    // Arrange
    let mut bytes = vec![7; 64];

    // Act
    let kept = split_off(&mut bytes);

    // Assert
    assert_eq!((kept, bytes), (None, vec![7; 64]));
}

/// The difference of two pictures in the visible colours, 0 to 255.
fn difference(one: &[u8], other: &[u8]) -> f64 {
    let shown = |pixel: &[u8], channel: usize| f64::from(pixel[channel]) * f64::from(pixel[3]) / 255.0;
    let sum: f64 = one
        .chunks_exact(4)
        .zip(other.chunks_exact(4))
        .flat_map(|(a, b)| (0..3).map(move |channel| (shown(a, channel) - shown(b, channel)).abs()))
        .sum();
    sum / (one.len() / 4 * 3) as f64
}

/// Needs the art folder; without it there is nothing to compare.
#[test]
fn the_pixels_of_blocks_are_the_picture_they_were_made_from() {
    // Arrange
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let pictures: Vec<_> = crate::package_assets::PACKAGE_ASSET_ENTRIES
        .iter()
        .filter_map(|(_, path)| path.strip_suffix(".png"))
        .filter(|name| assets.join(format!("{FOLDER}{name}.{EXTENSION}")).is_file())
        .filter(|name| ["img/", "tiles/", "skills/"].iter().any(|folder| name.starts_with(folder)))
        .step_by(700)
        .collect();

    // Act
    let differences: Vec<_> = pictures
        .iter()
        .map(|name| {
            let file = std::fs::read(assets.join(format!("{FOLDER}{name}.{EXTENSION}"))).unwrap();
            let mut blocks = BlockDecoder::decode(&file, 0, 0).unwrap();
            let kept = split_off(&mut blocks).unwrap();
            let webp = image::open(assets.join(format!("hd/{name}.webp"))).unwrap().into_rgba8();
            // The box is made of whole blocks and may pass the edge.
            let mut whole = image::RgbaImage::new(kept.full_width + 4, kept.full_height + 4);
            image::imageops::replace(&mut whole, &webp, 0, 0);
            let part = image::imageops::crop_imm(&whole, kept.x, kept.y, kept.width, kept.height);
            let right = (kept.x + kept.width).min(kept.full_width) - kept.x;
            let bottom = (kept.y + kept.height).min(kept.full_height) - kept.y;
            let cut = |picture: image::RgbaImage| {
                image::imageops::crop_imm(&picture, 0, 0, right, bottom).to_image().into_raw()
            };
            let pixels = pixels(&blocks, kept.width);
            let ours = image::RgbaImage::from_raw(kept.width, kept.height, pixels).unwrap();
            (difference(&cut(ours), &cut(part.to_image())), *name)
        })
        .collect();

    // Assert
    let worst = differences.iter().max_by(|a, b| a.0.total_cmp(&b.0));
    assert!(worst.is_none_or(|(difference, _)| *difference < 4.0), "{worst:?}");
    assert!(pictures.is_empty() || pictures.len() > 10, "{}", pictures.len());
}
