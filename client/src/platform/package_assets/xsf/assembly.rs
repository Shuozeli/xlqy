//! A whole converted sheet built cell by cell into a raw frame
//! (`frames::raw`), in steps a caller can spread over rendered frames.
//!
//! The pixels are allocated one row of cells at a time: clearing a whole
//! 60 MiB sheet first was the longest single step of loading it (15 ms on a
//! slow CPU).

// Only the browser/Electron reader (and tests) assemble sheets.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::sync::Arc;

use super::super::frames::raw;
use super::{SheetIndex, XsfError};

pub struct SheetAssembly {
    index: Arc<SheetIndex>,
    rgba: Vec<u8>,
    /// The next cell, row by row.
    next: u32,
}

impl SheetAssembly {
    /// `None` when the decoded sheet would be larger than `max_bytes`.
    pub fn new(index: Arc<SheetIndex>, max_bytes: usize) -> Option<Self> {
        let (width, height) = index.size();
        let bytes = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
        (bytes <= max_bytes).then(|| Self { index, rgba: Vec::with_capacity(bytes + raw::TRAILER), next: 0 })
    }

    /// Decode the next cell, whose frame `blob` finds in the pack of a
    /// sheet's path (`None`: the sheet's own). `true` once all are done.
    pub fn step<'a>(
        &mut self,
        blob: impl FnOnce(Option<&str>, super::FrameRef) -> Option<&'a [u8]>,
    ) -> Result<bool, XsfError> {
        let index = &self.index;
        let (column, row) = (self.next % index.columns(), self.next / index.columns());
        let Some((owner, frame)) = index.frame(column, row) else {
            return Ok(true);
        };
        if column == 0 {
            let row_bytes = index.size().0 as usize * index.cell_h as usize * 4;
            self.rgba.resize(self.rgba.len() + row_bytes, 0);
        }
        let cell = index.decode_cell(blob(owner, frame).ok_or(XsfError::Payload)?)?;
        index.blit_cell(&mut self.rgba, column, row, &cell).ok_or(XsfError::Geometry)?;
        self.next += 1;
        Ok(self.next == index.columns() * index.rows())
    }

    /// The raw frame; `None` before the last cell.
    pub fn finish(self) -> Option<Vec<u8>> {
        let (width, height) = self.index.size();
        let done = self.next == self.index.columns() * self.index.rows();
        done.then(|| raw::encode_rgba(width, height, self.rgba))
    }
}
