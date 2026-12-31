use std::sync::Arc;

use super::*;
use crate::package_assets::frames::{DecodedSheet, SpriteFrameKey};
use crate::package_assets::{AssetReference, MemoryPackage, PackageRead, PackageRequest};

const PALETTE: [u8; 12] = [0, 0, 0, 250, 10, 20, 30, 240, 50, 90, 80, 70];
const TRNS: [u8; 3] = [0, 255, 128];
const SHEET: &str = "enemies/sheets/abc1.png";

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

/// A 3 x 2 grid of 5 x 4 cells: transparent (index 0) around a few marks,
/// one cell left empty.
fn sheet_indices() -> (u32, u32, Vec<u8>) {
    let (width, height) = (15_u32, 8_u32);
    let mut indices = vec![0_u8; (width * height) as usize];
    for (i, value) in indices.iter_mut().enumerate() {
        let (x, y) = (i as u32 % width, i as u32 / width);
        let (column, row) = (x / 5, y / 4);
        if (column, row) != (1, 0) && x % 5 >= 1 && x % 5 <= 3 && y % 4 >= 1 {
            *value = ((x * 3 + y + column) % 4) as u8;
        }
    }
    (width, height, indices)
}

/// The launcher's writer for one indexed cell (`xsf/encode.rs`), with
/// ruzstd's encoder instead of libzstd: background = most common index
/// that is transparent, box = bounding box of the rest.
fn frame_file(cell: &[u8], cell_w: u32, cell_h: u32) -> Vec<u8> {
    let bg = 0_u8;
    let (mut x0, mut y0, mut x1, mut y1) = (cell_w, cell_h, 0, 0);
    for y in 0..cell_h {
        for x in 0..cell_w {
            if cell[(y * cell_w + x) as usize] != bg {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    if x1 == 0 {
        (x0, y0) = (0, 0);
    }
    let (w, h) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
    let boxed: Vec<u8> = (y0..y0 + h)
        .flat_map(|y| (x0..x0 + w).map(move |x| (x, y)))
        .map(|(x, y)| cell[(y * cell_w + x) as usize])
        .collect();
    let mut out = b"XSF1".to_vec();
    out.extend_from_slice(&[KIND_INDEXED, 0]);
    for v in [x0, y0, w, h] {
        out.extend_from_slice(&(v as u16).to_le_bytes());
    }
    out.push(bg);
    out.extend_from_slice(&(boxed.len() as u32).to_le_bytes());
    out.extend(ruzstd::encoding::compress_to_vec(&boxed[..], ruzstd::encoding::CompressionLevel::Fastest));
    out
}

/// The `.xsp` of `sheet_indices()` (every cell's frame in this pack) and
/// each cell's frame bytes.
fn converted() -> (Vec<u8>, Vec<Vec<u8>>) {
    let (width, _, indices) = sheet_indices();
    let (cell_w, cell_h, columns, rows) = (5_u32, 4_u32, 3_u32, 2_u32);
    let mut files = Vec::new();
    for row in 0..rows {
        for column in 0..columns {
            let cell: Vec<u8> = (0..cell_h)
                .flat_map(|y| {
                    let start = ((row * cell_h + y) * width + column * cell_w) as usize;
                    indices[start..start + cell_w as usize].to_vec()
                })
                .collect();
            files.push(frame_file(&cell, cell_w, cell_h));
        }
    }
    let mut pack = b"XSP1".to_vec();
    for v in [cell_w, cell_h, columns, rows] {
        pack.extend_from_slice(&(v as u16).to_le_bytes());
    }
    pack.push(KIND_INDEXED);
    pack.extend_from_slice(&4_u16.to_le_bytes());
    for (i, rgb) in PALETTE.chunks_exact(3).enumerate() {
        pack.extend_from_slice(&[rgb[0], rgb[1], rgb[2], TRNS.get(i).copied().unwrap_or(255)]);
    }
    pack.extend_from_slice(&0_u16.to_le_bytes());
    let mut blobs = Vec::new();
    for file in &files {
        pack.extend_from_slice(&0_u16.to_le_bytes());
        pack.extend_from_slice(&(blobs.len() as u32).to_le_bytes());
        pack.extend_from_slice(&(file.len() as u32).to_le_bytes());
        blobs.extend_from_slice(file);
    }
    pack.extend_from_slice(&blobs);
    (pack, files)
}

fn png_package() -> MemoryPackage {
    let (width, height, indices) = sheet_indices();
    let mut package = MemoryPackage::default();
    package.insert(SHEET.into(), Arc::new(indexed_png(width, height, &indices))).unwrap();
    package
}

/// Probe `request`, then decode the cells it named into a `CellPackage`.
fn cell_package(request: &PackageRequest<'_>, pack: &[u8], index: Arc<SheetIndex>) -> CellPackage {
    let mut probe = CellProbe::default();
    probe.insert_sheet(SHEET.into(), Arc::clone(&index));
    let _ = request.render_image(&probe);
    let mut package = CellPackage::default();
    for (sheet, column, row) in probe.into_cells().unwrap() {
        let (owner, frame) = index.frame(column, row).unwrap();
        assert_eq!(owner, None);
        let file = index.blob(pack, frame).unwrap();
        package.insert_cell(sheet, column, row, Arc::new(index.decode_cell(file).unwrap()));
    }
    package.insert_sheet(SHEET.into(), index);
    package
}

#[test]
fn xsf_cells_render_the_same_frames_as_the_png_sheet() {
    // Arrange
    let (index_bytes, _) = converted();
    let index = Arc::new(SheetIndex::parse(&index_bytes).unwrap());
    let png = png_package();
    let uris: Vec<String> = (0..2)
        .flat_map(|direction| (0..3).map(move |frame| (direction, frame)))
        .map(|(direction, frame)| SpriteFrameKey::new("enemies", "abc1", direction, frame, 5, 4, 3, 2).unwrap().uri())
        .collect();

    // Act
    let rendered: Vec<(Vec<u8>, Vec<u8>)> = uris
        .iter()
        .map(|uri| {
            let request = PackageRequest::parse(uri).unwrap();
            let cells = cell_package(&request, &index_bytes, Arc::clone(&index));
            (request.render_image(&cells).unwrap(), request.render_image(&png).unwrap())
        })
        .collect();

    // Assert
    for (uri, (from_xsf, from_png)) in uris.iter().zip(rendered) {
        assert_eq!(from_xsf, from_png, "{uri}");
    }
}

#[test]
fn whole_sheet_assembled_from_cells_equals_the_png_decode() {
    // Arrange
    let (pack, _) = converted();
    let index = Arc::new(SheetIndex::parse(&pack).unwrap());
    let (width, height, indices) = sheet_indices();
    let png = indexed_png(width, height, &indices);
    let mut assembly = SheetAssembly::new(Arc::clone(&index), usize::MAX).unwrap();

    // Act
    let mut steps = 1;
    while !assembly.step(|_, frame| index.blob(&pack, frame)).unwrap() {
        steps += 1;
    }
    let assembled = assembly.finish().unwrap();

    // Assert: one cell per step, and the pixels of the PNG decode.
    let decoded = crate::package_assets::frames::DecodedSheet::decode(&png).unwrap().into_raw_frame();
    assert_eq!((steps, assembled), (6, decoded));
}

#[test]
fn a_sheet_that_is_too_big_unfinished_or_broken_is_not_assembled() {
    // Arrange
    let (pack, _) = converted();
    let index = Arc::new(SheetIndex::parse(&pack).unwrap());
    let (width, height) = index.size();

    // Act
    let too_big = SheetAssembly::new(Arc::clone(&index), (width * height * 4 - 1) as usize);
    let mut unfinished = SheetAssembly::new(Arc::clone(&index), usize::MAX).unwrap();
    let first = unfinished.step(|_, frame| index.blob(&pack, frame));
    let mut broken = SheetAssembly::new(Arc::clone(&index), usize::MAX).unwrap();
    let missing = broken.step(|_, _| None);

    // Assert
    assert!(too_big.is_none());
    assert_eq!((first, unfinished.finish()), (Ok(false), None));
    assert_eq!(missing, Err(XsfError::Payload));
}

#[test]
fn truncated_or_invalid_frame_files_are_rejected() {
    // Arrange
    let (index_bytes, files) = converted();
    let index = SheetIndex::parse(&index_bytes).unwrap();
    let good = &files[0];
    let truncated = good[..good.len() - 3].to_vec();
    let mut bad_magic = good.clone();
    bad_magic[0] = b'Y';
    let mut rgba_kind = good.clone();
    rgba_kind[4] = KIND_RGBA;
    let mut box_outside = good.clone();
    box_outside[10] = 9; // w = 9 > cell width 5
    let mut wrong_len = good.clone();
    wrong_len[15] ^= 1;

    // Act
    let results = [&truncated, &bad_magic, &rgba_kind, &box_outside, &wrong_len, &Vec::new()]
        .map(|file| index.decode_cell(file).err());

    // Assert
    assert!(index.decode_cell(good).is_ok());
    assert_eq!(
        results,
        [
            Some(XsfError::Payload),
            Some(XsfError::Header),
            Some(XsfError::Kind),
            Some(XsfError::Geometry),
            Some(XsfError::Geometry),
            Some(XsfError::Header)
        ]
    );
}

#[test]
fn missing_cell_fails_the_render_so_the_reader_takes_the_png_path() {
    // Arrange
    let (index_bytes, _) = converted();
    let mut package = CellPackage::default();
    package.insert_sheet(SHEET.into(), Arc::new(SheetIndex::parse(&index_bytes).unwrap()));
    let uri = SpriteFrameKey::new("enemies", "abc1", 1, 2, 5, 4, 3, 2).unwrap().uri();
    let request = PackageRequest::parse(&uri).unwrap();

    // Act
    let result = request.render_image(&package);

    // Assert
    assert!(result.is_err());
}

/// A rider whose weapon glows: the sheet of the glow is not converted.
#[test]
fn a_whole_sheet_beside_converted_ones_is_cropped_and_asks_for_no_cells() {
    // Arrange
    const GLOW: &str = "player/warrior-male/ride-run-weapon-effect-1.png";
    let (index_bytes, _) = converted();
    let index = Arc::new(SheetIndex::parse(&index_bytes).unwrap());
    let pixels: Vec<u8> = (0..4 * 3 * 4).collect();
    let glow = Arc::new(DecodedSheet::from_rgba(4, 3, pixels).unwrap());
    let mut probe = CellProbe::default();
    probe.insert_sheet(SHEET.into(), Arc::clone(&index));
    probe.insert_whole(GLOW.into(), Arc::clone(&glow));
    let mut package = CellPackage::default();
    package.insert_sheet(SHEET.into(), index);
    package.insert_whole(GLOW.into(), glow);
    let sheet = AssetReference::Static("/static/player/warrior-male/ride-run-weapon-effect-1.png");
    let crop = |package: &dyn PackageRead| {
        assert!(package.decoded_cell(sheet, 1, 1, 2, 1).is_none());
        package.decoded_sheet(sheet).unwrap().crop(1, 1, 2, 1).unwrap()
    };

    // Act
    let _ = probe.decoded_cell(AssetReference::Static("/static/enemies/sheets/abc1.png"), 5, 4, 5, 4);
    let probed = crop(&probe);
    let cropped = crop(&package);

    // Assert
    assert_eq!(probed, cropped);
    assert_eq!(cropped.into_raw(), (20..28).collect::<Vec<u8>>());
    assert_eq!(probe.into_cells(), Some(vec![(SHEET.to_owned(), 1, 1)]));
}

#[test]
fn rectangle_across_cells_is_not_served_from_cells() {
    // Arrange: a request with a grid the sheet does not divide into (the
    // crop falls back to 7 x 4 logical cells that straddle 5 x 4 cells).
    let (index_bytes, _) = converted();
    let mut probe = CellProbe::default();
    probe.insert_sheet(SHEET.into(), Arc::new(SheetIndex::parse(&index_bytes).unwrap()));
    let uri = SpriteFrameKey::new("enemies", "abc1", 0, 1, 7, 4, 4, 2).unwrap().uri();
    let request = PackageRequest::parse(&uri).unwrap();

    // Act
    let _ = request.render_image(&probe);

    // Assert
    assert_eq!(probe.into_cells(), None);
}

#[test]
fn list_of_another_format_is_ignored_and_unsafe_lines_are_skipped() {
    // Arrange
    let future = "xlqy-xsf 3\nenemies/sheets/abc1.png\n";
    let mixed = "xlqy-xsf 2\nenemies/sheets/abc1.png\n../x.png\nnpcs/sheets/n1.jpg\nmounts/sheets/坐骑_1.png\n";

    // Act
    let parsed = (XsfList::parse(future), XsfList::parse(mixed));

    // Assert
    assert_eq!(parsed.0, None);
    let list = parsed.1.unwrap();
    assert_eq!(list.len(), 2);
    assert!(list.contains("mounts/sheets/坐骑_1.png"));
    assert_eq!(
        sheet_pack_relative("mounts/sheets/坐骑_1.png").as_deref(),
        Some("xsf/mounts/sheets/坐骑_1.xsp")
    );
}

#[test]
fn sheet_pack_with_a_short_cell_table_or_wrong_kind_is_rejected() {
    // Arrange
    let (full, _) = converted();
    // Cut inside the cell table.
    let short = full[..15 + 16 + 2 + 10 * 6 - 1].to_vec();
    let (mut kind, _) = converted();
    kind[12] = 2;

    // Act
    let results = (SheetIndex::parse(&short), SheetIndex::parse(&kind));

    // Assert
    assert_eq!(results, (Err(XsfError::Header), Err(XsfError::Kind)));
}

/// A pack of the same grid that keeps no frames and points every cell at
/// `SHEET`'s pack (a recoloured copy of it), with `pack_index` in its table.
fn referencing_pack(pack_index: u16) -> Vec<u8> {
    let (owner, _) = converted();
    let owner_index = SheetIndex::parse(&owner).unwrap();
    let mut pack = owner[..15 + 16].to_vec();
    pack.extend_from_slice(&1_u16.to_le_bytes());
    pack.extend_from_slice(&(SHEET.len() as u16).to_le_bytes());
    pack.extend_from_slice(SHEET.as_bytes());
    for row in 0..2 {
        for column in 0..3 {
            let (_, frame) = owner_index.frame(column, row).unwrap();
            pack.extend_from_slice(&pack_index.to_le_bytes());
            pack.extend_from_slice(&frame.offset.to_le_bytes());
            pack.extend_from_slice(&frame.len.to_le_bytes());
        }
    }
    pack
}

#[test]
fn cells_kept_in_a_referenced_pack_decode_like_their_own() {
    // Arrange
    let (owner_bytes, _) = converted();
    let owner = SheetIndex::parse(&owner_bytes).unwrap();
    let copy_bytes = referencing_pack(1);

    // Act
    let copy = SheetIndex::parse(&copy_bytes).unwrap();
    let (pack, frame) = copy.frame(2, 1).unwrap();

    // Assert
    assert_eq!(pack, Some(SHEET));
    let from_copy = copy.decode_cell(owner.blob(&owner_bytes, frame).unwrap()).unwrap();
    let (_, own_frame) = owner.frame(2, 1).unwrap();
    assert_eq!(from_copy, owner.decode_cell(owner.blob(&owner_bytes, own_frame).unwrap()).unwrap());
    assert_eq!(copy.blob(&copy_bytes, frame), None, "the copy holds no frame bytes");
}

#[test]
fn cell_pointing_past_the_referenced_packs_is_rejected() {
    // Arrange
    let bad = referencing_pack(2);

    // Act
    let parsed = SheetIndex::parse(&bad);

    // Assert
    assert_eq!(parsed, Err(XsfError::Header));
}
