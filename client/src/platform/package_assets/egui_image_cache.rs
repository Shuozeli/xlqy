//! Bounded cache of already-decoded `egui::ColorImage` entries for the browser
//! async `ImageLoader`.
//!
//! Because decoding happens asynchronously under `budget::run` before insertion
//! here, `egui`'s render pass never blocks the main thread decoding PNG/JPEG
//! UI bitmaps.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_egui::egui::ColorImage;

const MAX_PENDING: usize = 48;
const MAX_ENTRIES: usize = 256;
const MAX_READY_BYTES: usize = 64 * 1024 * 1024;

pub enum ImageLookup {
    Pending,
    Ready(Arc<ColorImage>),
    Failed(String),
}

enum Entry {
    Pending(u64),
    Ready {
        image: Arc<ColorImage>,
        bytes: usize,
        used: u64,
    },
    Failed {
        message: String,
        used: u64,
    },
}

pub struct ImageCacheState {
    entries: HashMap<String, Entry>,
    ticket: u64,
    tick: u64,
    ready_bytes: usize,
    pending: usize,
    ready_byte_limit: usize,
}

impl Default for ImageCacheState {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            ticket: 0,
            tick: 0,
            ready_bytes: 0,
            pending: 0,
            ready_byte_limit: MAX_READY_BYTES,
        }
    }
}

impl ImageCacheState {
    #[cfg(test)]
    pub fn with_ready_byte_limit(limit: usize) -> Self {
        Self {
            ready_byte_limit: limit,
            ..Self::default()
        }
    }

    fn next_tick(&mut self) -> u64 {
        self.tick = self.tick.wrapping_add(1);
        self.tick
    }

    pub fn lookup(&mut self, uri: &str) -> Option<ImageLookup> {
        let tick = self.next_tick();
        let entry = self.entries.get_mut(uri)?;
        Some(match entry {
            Entry::Pending(_) => ImageLookup::Pending,
            Entry::Ready { image, used, .. } => {
                *used = tick;
                ImageLookup::Ready(Arc::clone(image))
            }
            Entry::Failed { message, used } => {
                *used = tick;
                ImageLookup::Failed(message.clone())
            }
        })
    }

    pub fn begin(&mut self, uri: &str) -> Option<u64> {
        if self.pending >= MAX_PENDING || self.entries.contains_key(uri) {
            return None;
        }
        self.ticket = self.ticket.wrapping_add(1);
        let ticket = self.ticket;
        self.entries.insert(uri.to_owned(), Entry::Pending(ticket));
        self.pending += 1;
        Some(ticket)
    }

    pub fn finish(
        &mut self,
        uri: &str,
        ticket: u64,
        result: Result<Arc<ColorImage>, String>,
    ) -> bool {
        if !matches!(self.entries.get(uri), Some(Entry::Pending(current)) if *current == ticket) {
            return false;
        }
        self.entries.remove(uri);
        self.pending -= 1;
        let used = self.next_tick();
        match result {
            Ok(image) => {
                let bytes = image.pixels.len().saturating_mul(4);
                self.ready_bytes = self.ready_bytes.saturating_add(bytes);
                self.entries
                    .insert(uri.to_owned(), Entry::Ready { image, bytes, used });
            }
            Err(message) => {
                self.entries
                    .insert(uri.to_owned(), Entry::Failed { message, used });
            }
        }
        self.evict();
        true
    }

    pub fn forget(&mut self, uri: &str) {
        match self.entries.remove(uri) {
            Some(Entry::Pending(_)) => self.pending -= 1,
            Some(Entry::Ready { bytes, .. }) => self.ready_bytes = self.ready_bytes.saturating_sub(bytes),
            _ => {}
        }
    }

    pub fn forget_all(&mut self) {
        self.entries.clear();
        self.ready_bytes = 0;
        self.pending = 0;
    }

    pub fn byte_size(&self) -> usize {
        self.ready_bytes
            + self
                .entries
                .iter()
                .map(|(uri, entry)| {
                    uri.len()
                        + match entry {
                            Entry::Failed { message, .. } => message.len(),
                            Entry::Ready { .. } | Entry::Pending(_) => 0,
                        }
                })
                .sum::<usize>()
    }

    pub fn has_pending(&self) -> bool {
        self.pending > 0
    }

    fn evict(&mut self) {
        while self.entries.len() > MAX_ENTRIES || self.ready_bytes > self.ready_byte_limit {
            let oldest = self
                .entries
                .iter()
                .filter_map(|(uri, entry)| match entry {
                    Entry::Pending(_) => None,
                    Entry::Ready { used, .. } | Entry::Failed { used, .. } => Some((uri, *used)),
                })
                .min_by_key(|(_, used)| *used)
                .map(|(uri, _)| uri.clone());
            let Some(uri) = oldest else {
                break;
            };
            self.forget(&uri);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image_of(side: usize) -> Arc<ColorImage> {
        Arc::new(ColorImage::from_rgba_unmultiplied(
            [side, side],
            &vec![255; side * side * 4],
        ))
    }

    #[test]
    fn image_cache_tracks_pending_ready_and_lru_eviction() {
        let mut cache = ImageCacheState::with_ready_byte_limit(400);
        let t1 = cache.begin("xlqy://static/a.png").unwrap();
        assert!(matches!(
            cache.lookup("xlqy://static/a.png"),
            Some(ImageLookup::Pending)
        ));
        assert!(cache.has_pending());

        // 10x10 RGBA = 400 bytes fits.
        assert!(cache.finish("xlqy://static/a.png", t1, Ok(image_of(10))));
        assert!(!cache.has_pending());
        assert!(cache.byte_size() >= 400);
        assert!(matches!(
            cache.lookup("xlqy://static/a.png"),
            Some(ImageLookup::Ready(image)) if image.size == [10, 10]
        ));

        // Second 10x10 image evicts the oldest entry under the 400-byte cap.
        let t2 = cache.begin("xlqy://static/b.png").unwrap();
        assert!(cache.finish("xlqy://static/b.png", t2, Ok(image_of(10))));
        assert!(cache.lookup("xlqy://static/a.png").is_none());
        assert!(matches!(
            cache.lookup("xlqy://static/b.png"),
            Some(ImageLookup::Ready(image)) if image.size == [10, 10]
        ));

        // Failed lookup caches the error message.
        let t3 = cache.begin("xlqy://static/missing.png").unwrap();
        assert!(cache.finish("xlqy://static/missing.png", t3, Err("not found".into())));
        assert!(matches!(
            cache.lookup("xlqy://static/missing.png"),
            Some(ImageLookup::Failed(message)) if message == "not found"
        ));
    }

    #[test]
    fn stale_tickets_after_forget_all_are_ignored() {
        let mut cache = ImageCacheState::default();
        let t1 = cache.begin("xlqy://static/a.png").unwrap();
        cache.forget_all();
        assert!(!cache.finish("xlqy://static/a.png", t1, Ok(image_of(2))));
        assert!(cache.lookup("xlqy://static/a.png").is_none());
    }
}
