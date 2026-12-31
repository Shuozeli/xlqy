//! The render registry's general image cache: least recently used first,
//! bounded by GPU bytes like the original's `KmImgList` (it freed its ten
//! least recently used sprite files once they held more than 40 MB).
//! Prepared plans (local player, map halo, remote actors) retain their own
//! images; this cache only keeps everything else warm.

use bevy::platform::collections::HashMap;

use bevy::prelude::*;

/// GPU bytes the cache may keep alive (cropped frames are small, so this
/// holds several maps' worth of objects and effects).
pub(crate) const IMAGE_CACHE_BUDGET: u64 = 64 * 1024 * 1024;
/// Backstop for images whose size is not known yet (still loading).
pub(crate) const IMAGE_CACHE_MAX_ENTRIES: usize = 512;

struct Entry {
    handle: Handle<Image>,
    used: u64,
}

#[derive(Default)]
pub(crate) struct ImageCache {
    entries: HashMap<String, Entry>,
    clock: u64,
    /// The clock when the rendered frame began; `None` before `next_frame`.
    frame: Option<u64>,
}

impl ImageCache {
    /// The cached handle, marked as just used.
    pub(crate) fn get(&mut self, url: &str) -> Option<Handle<Image>> {
        self.clock += 1;
        let entry = self.entries.get_mut(url)?;
        entry.used = self.clock;
        Some(entry.handle.clone())
    }

    /// The cached handle without marking it used.
    pub(crate) fn peek(&self, url: &str) -> Option<&Handle<Image>> {
        self.entries.get(url).map(|entry| &entry.handle)
    }

    pub(crate) fn insert(&mut self, url: String, handle: Handle<Image>) {
        self.clock += 1;
        self.entries.insert(
            url,
            Entry {
                handle,
                used: self.clock,
            },
        );
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// A rendered frame ends: what is used from here on belongs to the next.
    pub(crate) fn next_frame(&mut self) {
        self.frame = Some(self.clock);
    }

    /// Drops least recently used entries until the known bytes fit `budget`
    /// and the entry count fits `max_entries`. Returns how many were dropped.
    ///
    /// What the rendered frame used stays: its sprites hold those images
    /// anyway, and a blank actor's first frame is shown one frame after it
    /// loads. Dropped in between it was loaded again every frame, and the
    /// actor stayed blank until its whole sheet was ready.
    pub(crate) fn evict(
        &mut self,
        budget: u64,
        max_entries: usize,
        bytes: impl Fn(AssetId<Image>) -> u64,
    ) -> usize {
        let mut total: u64 = self
            .entries
            .values()
            .map(|entry| bytes(entry.handle.id()))
            .sum();
        if total <= budget && self.entries.len() <= max_entries {
            return 0;
        }
        let mut order: Vec<(u64, String)> = self
            .entries
            .iter()
            .filter(|(_, entry)| self.frame.is_none_or(|frame| entry.used <= frame))
            .map(|(url, entry)| (entry.used, url.clone()))
            .collect();
        order.sort_unstable();
        let mut dropped = 0;
        for (_, url) in order {
            if total <= budget && self.entries.len() <= max_entries {
                break;
            }
            if let Some(entry) = self.entries.remove(&url) {
                total = total.saturating_sub(bytes(entry.handle.id()));
                dropped += 1;
            }
        }
        dropped
    }
}

/// Bytes a loaded image occupies on the GPU: every mip level of every layer.
pub(crate) fn gpu_bytes(image: &Image) -> u64 {
    let descriptor = &image.texture_descriptor;
    let (block_width, block_height) = descriptor.format.block_dimensions();
    let block = u64::from(descriptor.format.block_copy_size(None).unwrap_or(4));
    let mut total = 0u64;
    for level in 0..descriptor.mip_level_count.max(1) {
        let width = (descriptor.size.width >> level).max(1);
        let height = (descriptor.size.height >> level).max(1);
        total += u64::from(width.div_ceil(block_width))
            * u64::from(height.div_ceil(block_height))
            * block;
    }
    total * u64::from(descriptor.size.depth_or_array_layers.max(1))
}

/// `Last`: keep the registry's cache inside its budget.
pub(crate) fn evict_image_cache(
    mut registry: ResMut<super::WorldVisualRegistry>,
    images: Res<Assets<Image>>,
) {
    // Nothing reads the registry's change tick; eviction is bookkeeping.
    let registry = registry.bypass_change_detection();
    static LIMITS: std::sync::LazyLock<(u64, usize)> =
        std::sync::LazyLock::new(|| cache_limits(crate::runtime_config::play_mode::from_page().is_some()));
    let (budget, max_entries) = &*LIMITS;
    registry
        .images
        .evict(*budget, *max_entries, |id| images.get(id).map_or(0, gpu_bytes));
    registry.images.next_frame();
}

/// The desktop shell's larger cache: a monster-dense map animates more large
/// frames than 64 MiB holds, so frames were evicted and decoded again over
/// and over (七星洞二层 at 4x CPU throttle: frames over 100 ms 6 -> 1.5).
/// Browser tabs keep the original budget.
pub(crate) const DESKTOP_IMAGE_CACHE_BUDGET: u64 = 3 * IMAGE_CACHE_BUDGET;
pub(crate) const DESKTOP_IMAGE_CACHE_MAX_ENTRIES: usize = 2 * IMAGE_CACHE_MAX_ENTRIES;

/// `(GPU bytes, entries)` the cache may hold.
pub(crate) fn cache_limits(desktop: bool) -> (u64, usize) {
    if desktop {
        (DESKTOP_IMAGE_CACHE_BUDGET, DESKTOP_IMAGE_CACHE_MAX_ENTRIES)
    } else {
        (IMAGE_CACHE_BUDGET, IMAGE_CACHE_MAX_ENTRIES)
    }
}
