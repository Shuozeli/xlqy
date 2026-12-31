//! The packages the renderers read decoded XSF cells through.

// Only the browser/Electron reader (and tests) read XSF files.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use super::super::frames::DecodedSheet;
use super::super::{relative_path, AssetError, AssetReference, PackageRead};
use super::SheetIndex;

/// Decoded cells for one request, keyed by `assets/`-relative sheet path, and
/// whole decoded sheets for the ones that are not converted.
/// Reads nothing else: a rectangle it lacks fails the render, and the reader
/// then takes the PNG path.
#[derive(Default)]
pub struct CellPackage {
    sheets: HashMap<String, Arc<SheetIndex>>,
    whole: HashMap<String, Arc<DecodedSheet>>,
    cells: HashMap<(String, u32, u32), Arc<Vec<u8>>>,
}

impl CellPackage {
    pub fn insert_sheet(&mut self, sheet: String, index: Arc<SheetIndex>) {
        self.sheets.insert(sheet, index);
    }

    pub fn insert_whole(&mut self, sheet: String, decoded: Arc<DecodedSheet>) {
        self.whole.insert(sheet, decoded);
    }

    pub fn insert_cell(&mut self, sheet: String, column: u32, row: u32, rgba: Arc<Vec<u8>>) {
        self.cells.insert((sheet, column, row), rgba);
    }
}

impl PackageRead for CellPackage {
    fn read(&self, _reference: AssetReference<'_>) -> Result<Vec<u8>, AssetError> {
        Err(AssetError::MissingFile)
    }

    fn decoded_sheet(&self, reference: AssetReference<'_>) -> Option<Arc<DecodedSheet>> {
        self.whole.get(&relative_path(reference).ok()?).cloned()
    }

    fn sheet_size(&self, reference: AssetReference<'_>) -> Option<(u32, u32)> {
        Some(self.sheets.get(&relative_path(reference).ok()?)?.size())
    }

    fn decoded_cell(
        &self,
        reference: AssetReference<'_>,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    ) -> Option<image::RgbaImage> {
        let sheet = relative_path(reference).ok()?;
        let index = self.sheets.get(&sheet)?;
        let (column, row) = index.cell_of(x, y, width, height)?;
        let rgba = self.cells.get(&(sheet, column, row))?;
        index.crop(rgba, x, y, width, height)
    }
}

/// Runs a render against the sheet indexes only and records which cells it
/// asks for, so the reader fetches exactly the cells the real render
/// (through the same crop code) will read. Every such cell is answered with a
/// 1 x 1 placeholder; the probe's output is discarded. Sheets that are there
/// whole are cropped as usual and ask for no cells.
#[derive(Default)]
pub struct CellProbe {
    sheets: HashMap<String, Arc<SheetIndex>>,
    whole: HashMap<String, Arc<DecodedSheet>>,
    wanted: RefCell<Vec<(String, u32, u32)>>,
    missed: RefCell<bool>,
}

impl CellProbe {
    pub fn insert_sheet(&mut self, sheet: String, index: Arc<SheetIndex>) {
        self.sheets.insert(sheet, index);
    }

    pub fn insert_whole(&mut self, sheet: String, decoded: Arc<DecodedSheet>) {
        self.whole.insert(sheet, decoded);
    }

    /// Every distinct `(sheet, column, row)` asked for, in first-use order,
    /// or `None` when a rectangle was not inside one converted cell.
    pub fn into_cells(self) -> Option<Vec<(String, u32, u32)>> {
        (!self.missed.into_inner()).then(|| self.wanted.into_inner())
    }
}

impl PackageRead for CellProbe {
    fn read(&self, _reference: AssetReference<'_>) -> Result<Vec<u8>, AssetError> {
        *self.missed.borrow_mut() = true;
        Err(AssetError::MissingFile)
    }

    fn decoded_sheet(&self, reference: AssetReference<'_>) -> Option<Arc<DecodedSheet>> {
        self.whole.get(&relative_path(reference).ok()?).cloned()
    }

    fn sheet_size(&self, reference: AssetReference<'_>) -> Option<(u32, u32)> {
        Some(self.sheets.get(&relative_path(reference).ok()?)?.size())
    }

    fn decoded_cell(
        &self,
        reference: AssetReference<'_>,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    ) -> Option<image::RgbaImage> {
        let sheet = relative_path(reference).ok();
        if sheet.as_ref().is_some_and(|sheet| self.whole.contains_key(sheet)) {
            return None;
        }
        let cell = sheet.and_then(|sheet| {
            let (column, row) = self.sheets.get(&sheet)?.cell_of(x, y, width, height)?;
            Some((sheet, column, row))
        });
        let Some(cell) = cell else {
            *self.missed.borrow_mut() = true;
            return None;
        };
        let mut wanted = self.wanted.borrow_mut();
        if !wanted.contains(&cell) {
            wanted.push(cell);
        }
        Some(image::RgbaImage::from_pixel(1, 1, image::Rgba([255; 4])))
    }
}
