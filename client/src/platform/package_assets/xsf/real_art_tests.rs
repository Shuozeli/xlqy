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
