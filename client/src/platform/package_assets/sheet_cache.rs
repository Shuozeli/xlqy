//! Byte-bounded, least-recently-used cache of decoded package sheets.
//!
//! Generated actor frames crop many frames from the same few sheets. Each
//! sheet is decoded once while it stays inside the budget; a sheet larger
//! than `MAX_CACHED_SHEET_BYTES` is never retained.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use super::frames::{DecodedSheet, MAX_CACHED_SHEET_BYTES};

pub struct SheetCache {
    budget: usize,
    bytes: usize,
    sheets: HashMap<String, Arc<DecodedSheet>>,
    order: VecDeque<String>,
}

impl SheetCache {
    pub fn new(budget: usize) -> Self {
        Self {
            budget,
            bytes: 0,
            sheets: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn get(&mut self, relative: &str) -> Option<Arc<DecodedSheet>> {
        let sheet = self.sheets.get(relative)?.clone();
        self.touch(relative);
        Some(sheet)
    }

    /// Whether `relative` is cached, without counting it as a use.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn contains(&self, relative: &str) -> bool {
        self.sheets.contains_key(relative)
    }

    /// Whether a sheet of `bytes` decoded bytes may be retained at all.
    pub fn admits(&self, bytes: usize) -> bool {
        bytes <= MAX_CACHED_SHEET_BYTES && bytes <= self.budget
    }

    pub fn insert(&mut self, relative: String, sheet: Arc<DecodedSheet>) {
        let size = sheet.byte_len();
        if !self.admits(size) {
            return;
        }
        if let Some(previous) = self.sheets.remove(&relative) {
            self.bytes -= previous.byte_len();
            self.order.retain(|key| key != &relative);
        }
        while self.bytes + size > self.budget {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(evicted) = self.sheets.remove(&oldest) {
                self.bytes -= evicted.byte_len();
            }
        }
        self.bytes += size;
        self.order.push_back(relative.clone());
        self.sheets.insert(relative, sheet);
    }

    fn touch(&mut self, relative: &str) {
        if let Some(index) = self.order.iter().position(|key| key == relative) {
            if let Some(key) = self.order.remove(index) {
                self.order.push_back(key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(width: u32) -> Arc<DecodedSheet> {
        let image = image::RgbaImage::new(width, 1);
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        Arc::new(DecodedSheet::decode(&png.into_inner()).unwrap())
    }

    #[test]
    fn least_recently_used_sheet_is_evicted_first() {
        // Arrange: three 16-byte sheets in a 32-byte budget.
        let mut cache = SheetCache::new(32);
        cache.insert("a".into(), sheet(4));
        cache.insert("b".into(), sheet(4));
        cache.get("a");

        // Act
        cache.insert("c".into(), sheet(4));

        // Assert
        assert!(cache.get("a").is_some());
        assert!(cache.get("b").is_none());
        assert!(cache.get("c").is_some());
        assert_eq!(cache.bytes(), 32);
    }

    #[test]
    fn sheet_larger_than_the_budget_is_not_retained() {
        // Arrange
        let mut cache = SheetCache::new(8);

        // Act
        cache.insert("wide".into(), sheet(4));

        // Assert
        assert!(cache.get("wide").is_none());
        assert_eq!(cache.bytes(), 0);
    }

    #[test]
    fn reinserting_a_sheet_does_not_double_count_it() {
        // Arrange
        let mut cache = SheetCache::new(64);
        cache.insert("a".into(), sheet(4));

        // Act
        cache.insert("a".into(), sheet(4));

        // Assert
        assert_eq!(cache.bytes(), 16);
    }
}
