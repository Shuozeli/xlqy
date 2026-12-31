//! Local exactness check on real art (not run by CI: `#[ignore]`, needs the
//! private art and a launcher conversion of it):
//!
//! ```text
//! XLQY_XSF_CONTENT=<content dir with assets/ and assets/xsf/> \
//!   cargo test --release -p xlqy-bevy -- --ignored xsf_frames_of_real_art
//! ```
//!
//! Samples cells across every sheet category (round-robin over categories,
//! random sheets and cells, `XLQY_XSF_SEED` or the clock as seed) and
//! compares the client's XSF decode with the client's PNG sheet decode.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use super::*;
use crate::package_assets::frames::{raw, DecodedSheet};
use crate::package_assets::{relative_path, MemoryPackage, PackageRequest};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % below.max(1)
    }
}

#[test]
#[ignore = "needs the private art and its XSF conversion"]
fn xsf_frames_of_real_art_equal_the_png_crops() {
    // Arrange
    let content = PathBuf::from(std::env::var("XLQY_XSF_CONTENT").expect("XLQY_XSF_CONTENT"));
    let assets = content.join("assets");
    let target: usize = std::env::var("XLQY_XSF_FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(2400);
    let seed = std::env::var("XLQY_XSF_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or_else(|| {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64
    });
    let mut rng = Lcg(seed);
    let list = std::fs::read_to_string(assets.join(LIST_RELATIVE)).unwrap();
    let list = XsfList::parse(&list).unwrap();
    let mut by_category: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for sheet in &list.sheets {
        let category = sheet.split('/').next().unwrap().to_owned();
        by_category.entry(category).or_default().push(sheet.clone());
    }
    for sheets in by_category.values_mut() {
        sheets.sort();
        for i in (1..sheets.len()).rev() {
            sheets.swap(i, rng.next(i + 1));
        }
    }

    // Act
    let mut checked: BTreeMap<String, usize> = BTreeMap::new();
    let mut mismatches = Vec::new();
    let mut total = 0;
    'outer: loop {
        let mut progressed = false;
        for (category, sheets) in by_category.iter_mut() {
            let Some(sheet) = sheets.pop() else { continue };
            progressed = true;
            let pack_bytes = std::fs::read(assets.join(sheet_pack_relative(&sheet).unwrap())).unwrap();
            let index = SheetIndex::parse(&pack_bytes).unwrap();
            let png = std::fs::read(assets.join(&sheet)).unwrap();
            let decoded = DecodedSheet::decode(&png).unwrap();
            assert_eq!((decoded.width(), decoded.height()), index.size(), "{sheet}");
            for _ in 0..6.min((index.columns() * index.rows()) as usize) {
                let (column, row) = (rng.next(index.columns() as usize) as u32, rng.next(index.rows() as usize) as u32);
                let (owner, frame) = index.frame(column, row).unwrap();
                let cell = match owner {
                    None => index.decode_cell(index.blob(&pack_bytes, frame).unwrap()).unwrap(),
                    Some(other) => {
                        let other_bytes = std::fs::read(assets.join(sheet_pack_relative(other).unwrap())).unwrap();
                        let other_index = SheetIndex::parse(&other_bytes).unwrap();
                        index.decode_cell(other_index.blob(&other_bytes, frame).unwrap()).unwrap()
                    }
                };
                let (w, h) = (index.size().0 / index.columns(), index.size().1 / index.rows());
                let expected = decoded.crop(column * w, row * h, w, h).unwrap().into_raw();
                // As the reader hands it to the image loader.
                let handed = raw::into_rgba(raw::encode_rgba(w, h, cell)).unwrap();
                if handed != (w, h, expected) {
                    mismatches.push(format!("{sheet} {column}/{row}"));
                }
                *checked.entry(category.clone()).or_default() += 1;
                total += 1;
            }
            if total >= target {
                break 'outer;
            }
        }
        if !progressed {
            break;
        }
    }

    // Assert
    println!("seed {seed}: {total} frames checked {checked:?}, {} mismatches", mismatches.len());
    assert!(total >= target.min(2000), "only {total} frames sampled");
    assert!(mismatches.is_empty(), "{mismatches:?}");
}

/// `sheet` assembled cell by cell into a raw frame, as the reader does.
fn assembled(assets: &std::path::Path, sheet: &str) -> (u32, u32, Vec<u8>) {
    let read = |sheet: &str| std::fs::read(assets.join(sheet_pack_relative(sheet).unwrap())).unwrap();
    let bytes = read(sheet);
    let index = Arc::new(SheetIndex::parse(&bytes).unwrap());
    let shared: BTreeMap<&str, (Vec<u8>, SheetIndex)> = index
        .shared_packs()
        .map(|path| {
            let bytes = read(path);
            let index = SheetIndex::parse(&bytes).unwrap();
            (path, (bytes, index))
        })
        .collect();
    let mut assembly = SheetAssembly::new(Arc::clone(&index), usize::MAX).unwrap();
    while !assembly
        .step(|owner, frame| match owner {
            None => index.blob(&bytes, frame),
            Some(path) => shared[path].1.blob(&shared[path].0, frame),
        })
        .unwrap()
    {}
    raw::into_rgba(assembly.finish().unwrap()).unwrap()
}

#[test]
#[ignore = "needs the private art and its XSF conversion"]
fn assembled_real_sheets_equal_the_png_decode() {
    // Arrange
    let assets = PathBuf::from(std::env::var("XLQY_XSF_CONTENT").expect("XLQY_XSF_CONTENT")).join("assets");
    let list = XsfList::parse(&std::fs::read_to_string(assets.join(LIST_RELATIVE)).unwrap()).unwrap();
    let mut sheets: Vec<String> = list.sheets.into_iter().collect();
    sheets.sort();
    let step = sheets.len() / 60;

    // Act
    let mismatches: Vec<&String> = sheets
        .iter()
        .step_by(step.max(1))
        .filter(|sheet| {
            let png = std::fs::read(assets.join(sheet)).unwrap();
            assembled(&assets, sheet) != DecodedSheet::decode(&png).unwrap().into_rgba()
        })
        .collect();

    // Assert
    assert!(mismatches.is_empty(), "{mismatches:?}");
}

/// Riders whose weapon glows take mount, clothes and weapon from converted cells
/// and the glow from its whole sheet (`web::package_source::xsf::load`); before,
/// all of it came from the PNG files.
#[test]
#[ignore = "needs the private art and its XSF conversion"]
fn riders_from_cells_and_whole_sheets_equal_the_png_riders() {
    // Arrange
    let assets = PathBuf::from(std::env::var("XLQY_XSF_CONTENT").expect("XLQY_XSF_CONTENT")).join("assets");
    let list = XsfList::parse(&std::fs::read_to_string(assets.join(LIST_RELATIVE)).unwrap()).unwrap();
    let target: usize = std::env::var("XLQY_XSF_RIDERS").ok().and_then(|v| v.parse().ok()).unwrap_or(400);
    let mut rng = Lcg(17);
    let professions = ["warrior", "taoist", "mage"];
    let mut sheets: BTreeMap<String, Arc<DecodedSheet>> = BTreeMap::new();
    let mut seen = BTreeMap::new();
    let mut mismatches = Vec::new();

    // Act
    for _ in 0..target * 50 {
        if seen.len() == target {
            break;
        }
        let uri = format!(
            "xlqy://generated/mount/{}/{}/{}/{}/{}/{}/{}/{}/{}.png",
            professions[rng.next(3)],
            1 + rng.next(10),
            ["male", "female"][rng.next(2)],
            ["stand", "run"][rng.next(2)],
            rng.next(8),
            rng.next(10),
            1 + rng.next(12),
            1 + rng.next(12),
            1 + rng.next(4),
        );
        let Ok(request) = PackageRequest::parse(&uri) else { continue };
        let Ok(required) = request.required() else { continue };
        let required: Vec<String> = required.into_iter().map(|sheet| relative_path(sheet).unwrap()).collect();
        let converted = required.iter().filter(|sheet| list.contains(sheet)).count();
        assert!(converted > 0 && converted < required.len(), "{uri}: {required:?}");
        let (mut files, mut probe, mut package) =
            (MemoryPackage::default(), CellProbe::default(), CellPackage::default());
        let mut packs = BTreeMap::new();
        for sheet in required {
            let png = Arc::new(std::fs::read(assets.join(&sheet)).unwrap());
            if list.contains(&sheet) {
                let pack = std::fs::read(assets.join(sheet_pack_relative(&sheet).unwrap())).unwrap();
                let index = Arc::new(SheetIndex::parse(&pack).unwrap());
                probe.insert_sheet(sheet.clone(), Arc::clone(&index));
                package.insert_sheet(sheet.clone(), Arc::clone(&index));
                packs.insert(sheet.clone(), (pack, index));
            } else {
                let decoded = sheets
                    .entry(sheet.clone())
                    .or_insert_with(|| Arc::new(DecodedSheet::decode(&png).unwrap()));
                assert!(decoded.byte_len() <= crate::package_assets::frames::MAX_CACHED_SHEET_BYTES, "{sheet}");
                probe.insert_whole(sheet.clone(), Arc::clone(decoded));
                package.insert_whole(sheet.clone(), Arc::clone(decoded));
            }
            files.insert(sheet, png).unwrap();
        }
        let _ = request.render_image(&probe);
        for (sheet, column, row) in probe.into_cells().unwrap() {
            let (pack, index) = &packs[&sheet];
            let (owner, frame) = index.frame(column, row).unwrap();
            let cell = match owner {
                None => index.decode_cell(index.blob(pack, frame).unwrap()).unwrap(),
                Some(other) => {
                    let other = std::fs::read(assets.join(sheet_pack_relative(other).unwrap())).unwrap();
                    let other_index = SheetIndex::parse(&other).unwrap();
                    index.decode_cell(other_index.blob(&other, frame).unwrap()).unwrap()
                }
            };
            package.insert_cell(sheet, column, row, Arc::new(cell));
        }
        let (now, before) = (request.render_image(&package).unwrap(), request.render_image(&files).unwrap());
        if now != before {
            mismatches.push(uri.clone());
        }
        let (_, _, pixels) = raw::into_rgba(before).unwrap();
        seen.insert(uri, pixels.chunks_exact(4).filter(|pixel| pixel[3] != 0).count());
    }

    // Assert
    let least = seen.values().min().unwrap();
    println!("{} riders compared, {} mismatches, at least {least} drawn pixels", seen.len(), mismatches.len());
    assert_eq!(seen.len(), target);
    assert!(*least > 0, "an empty rider proves nothing");
    assert!(mismatches.is_empty(), "{mismatches:?}");
}
