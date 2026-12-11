//! The launcher's install-time split of oversized actor sheets
//! (`launcher/crates/xlqy-launcher-core/src/split.rs`).
//!
//! A sheet over the native-decoder edge (4096 px) or the decoded-sheet cache
//! limit (`MAX_CACHED_SHEET_BYTES`) used to be decoded from its first row for
//! every frame request. The desktop launcher writes each frame of such a
//! sheet as `split/<category>/<id>/<direction>_<frame>.png` and lists the
//! sheet in `split/index.txt`:
//!
//! ```text
//! xlqy-sheet-split 1
//! enemies/<id> <columns> <rows> <cell_w> <cell_h>
//! ```
//!
//! A frame is read from its split file only when the request names the same
//! grid as the index line; everything else (and every error) keeps the sheet
//! path. A split frame decodes to the same RGBA as the sheet crop.

// Only the browser/Electron reader (and tests) read split frames.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::collections::HashMap;

use super::SpriteFrameKey;

/// `assets/`-relative path of the index.
pub const INDEX_RELATIVE: &str = "split/index.txt";
/// The only index format this client reads.
const HEADER: &str = "xlqy-sheet-split 1";

/// `<category>/<id>` -> `(columns, rows, cell_w, cell_h)` of every split sheet.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SplitIndex {
    sheets: HashMap<String, (u32, u32, u32, u32)>,
}

/// One frame's split file and the size its PNG must decode to.
#[derive(Debug, PartialEq, Eq)]
pub struct SplitFrame {
    pub path: String,
    pub width: u32,
    pub height: u32,
}

impl SplitIndex {
    /// `None` for another format version; malformed lines are skipped.
    pub fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()?.trim() != HEADER {
            return None;
        }
        let mut sheets = HashMap::new();
        for line in lines {
            let fields: Vec<&str> = line.split_ascii_whitespace().collect();
            let [sheet, columns, rows, cell_w, cell_h] = fields.as_slice() else {
                continue;
            };
            let numbers = [columns, rows, cell_w, cell_h].map(|field| field.parse::<u32>().ok());
            let [Some(columns), Some(rows), Some(cell_w), Some(cell_h)] = numbers else {
                continue;
            };
            if columns > 0 && rows > 0 && cell_w > 0 && cell_h > 0 {
                sheets.insert((*sheet).to_owned(), (columns, rows, cell_w, cell_h));
            }
        }
        Some(Self { sheets })
    }

    pub fn len(&self) -> usize {
        self.sheets.len()
    }

    /// The split file of `key`'s frame, when its sheet was split with the
    /// grid the request names.
    pub fn frame(&self, key: &SpriteFrameKey) -> Option<SplitFrame> {
        let sheet = format!("{}/{}", key.category_name(), key.id);
        let &(columns, rows, width, height) = self.sheets.get(&sheet)?;
        (key.columns == columns && key.rows == rows && key.frame < columns && key.direction < rows)
            .then(|| SplitFrame {
                path: format!("split/{sheet}/{}_{}.png", key.direction, key.frame),
                width,
                height,
            })
    }
}

#[cfg(all(test, not(feature = "godot_host")))]
#[path = "split_tests.rs"]
mod tests;
