use std::sync::Arc;

use super::*;
use crate::package_assets::frames::raw;
use crate::package_assets::frames::sheet::SheetDecoder;
use crate::package_assets::MemoryPackage;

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
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(indices).unwrap();
    }
    bytes
}

/// A 3 x 2 grid of 4 x 3 cells; every pixel a palette index 0..=3.
fn sheet_indices() -> (u32, u32, Vec<u8>) {
    let (width, height) = (12, 6);
    let indices = (0..width * height).map(|i| ((i * 5 + i / 7) % 4) as u8).collect();
    (width, height, indices)
}

/// What the launcher writes for (`direction`, `frame`): the cell's indices
/// with the sheet's palette and tRNS.
fn split_frame_png(direction: u32, frame: u32) -> Vec<u8> {
    let (width, _, indices) = sheet_indices();
    let (cell_w, cell_h) = (4, 3);
    let mut cell = Vec::new();
    for y in direction * cell_h..(direction + 1) * cell_h {
        let start = (y * width + frame * cell_w) as usize;
        cell.extend_from_slice(&indices[start..start + cell_w as usize]);
    }
    indexed_png(cell_w, cell_h, &cell)
}

/// The web reader's pure-Rust split-frame decode (`decode_static_png`).
fn decode_split(png: &[u8]) -> Vec<u8> {
    let mut decoder = SheetDecoder::new(png).unwrap();
    while !decoder.step(usize::MAX).unwrap() {}
    decoder.finish().unwrap().raw_frame()
}

#[test]
fn split_frame_gives_the_same_raw_bytes_as_the_sheet_crop() {
    // Arrange
    let (width, height, indices) = sheet_indices();
    let mut package = MemoryPackage::default();
    package
        .insert("enemies/sheets/abc1.png".into(), Arc::new(indexed_png(width, height, &indices)))
        .unwrap();
    let key = SpriteFrameKey::new("enemies", "abc1", 1, 2, 4, 3, 3, 2).unwrap();
    let index = SplitIndex::parse("xlqy-sheet-split 1\nenemies/abc1 3 2 4 3\n").unwrap();

    // Act
    let from_sheet = raw::encode(&key.render_rgba(&package).unwrap());
    let from_split = decode_split(&split_frame_png(1, 2));

    // Assert
    assert_eq!(
        index.frame(&key),
        Some(SplitFrame { path: "split/enemies/abc1/1_2.png".into(), width: 4, height: 3 })
    );
    assert_eq!(from_split, from_sheet);
}

#[test]
fn request_with_another_grid_keeps_the_sheet_path() {
    // Arrange
    let index = SplitIndex::parse("xlqy-sheet-split 1\nenemies/abc1 3 2 4 3\n").unwrap();
    let other_grid = SpriteFrameKey::new("enemies", "abc1", 0, 0, 4, 3, 6, 2).unwrap();
    let other_category = SpriteFrameKey::new("npcs", "abc1", 0, 0, 4, 3, 3, 2).unwrap();
    let past_the_grid = SpriteFrameKey::new("enemies", "abc1", 2, 0, 4, 3, 3, 2).unwrap();

    // Act
    let paths = [&other_grid, &other_category, &past_the_grid].map(|key| index.frame(key));

    // Assert
    assert_eq!(paths, [None, None, None]);
}

#[test]
fn index_of_another_format_is_ignored_and_bad_lines_are_skipped() {
    // Arrange
    let future = "xlqy-sheet-split 2\nenemies/abc1 3 2 4 3\n";
    let mixed = "xlqy-sheet-split 1\nenemies/abc1 3 2 4 3\nbroken line\npets/p1 0 2 4 3\nnpcs/n1 x 2 4 3\n";

    // Act
    let parsed = (SplitIndex::parse(future), SplitIndex::parse(mixed));

    // Assert
    assert_eq!(parsed.0, None);
    assert_eq!(parsed.1.map(|index| index.len()), Some(1));
}
