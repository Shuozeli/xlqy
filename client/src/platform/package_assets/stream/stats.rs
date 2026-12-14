//! Counters of the asset stream, published in the render report as
//! `asset_stream` so browser tests can assert traffic from inside the page.

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize)]
pub struct StreamStats {
    /// Files requested by renderers (generated frames count their sheets).
    pub requests: u64,
    /// Answered from the in-memory cache.
    pub memory_hits: u64,
    /// Waited for another request's fetch of the same file.
    pub coalesced: u64,
    /// Answered from the persistent store (no network).
    pub store_hits: u64,
    /// Network fetches started (including retries).
    pub fetches: u64,
    pub fetched_bytes: u64,
    pub retries: u64,
    /// Fetches sent to a mirror origin (the primary had failed).
    pub mirror_fetches: u64,
    pub failures: u64,
    /// Files written to the persistent store, and entries evicted from it.
    pub stored: u64,
    pub store_evictions: u64,
    pub memory_evictions: u64,
    /// Prefetches started for likely-next content (portal destinations).
    pub prefetches: u64,
    pub in_flight: u64,
    pub peak_in_flight: u64,
    /// Packed origin: directory shards and whole packs fetched, and pack
    /// members other than the requested file put into the caches.
    pub shard_fetches: u64,
    pub pack_fetches: u64,
    pub unpacked_files: u64,
    /// Answered from the player's imported resource pack (no network), and
    /// its files that were not the current release's (fetched instead).
    pub imported_files: u64,
    pub imported_bytes: u64,
    pub imported_stale: u64,
    /// Generated frames (sprite, mount, player) by how they were made:
    /// from the desktop launcher's XSF cells, from decoded (cached) PNG
    /// sheets, or by streaming PNG rows of a sheet too large to cache.
    /// Count, total and longest load time in microseconds (request to
    /// rendered bytes, fetches and budget waits included).
    pub xsf_frames: u64,
    pub xsf_frame_us: u64,
    pub xsf_frame_max_us: u64,
    pub sheet_frames: u64,
    pub sheet_frame_us: u64,
    pub sheet_frame_max_us: u64,
    pub streamed_frames: u64,
    pub streamed_frame_us: u64,
    pub streamed_frame_max_us: u64,
    /// Static images (map tiles, map objects, UI images, the minimap): count,
    /// total and longest request-to-pixels time, and the parts of that total
    /// spent reading the file and turning it into RGBA (microseconds).
    /// `map_pack_images` of them came from the desktop launcher's map packs.
    pub static_images: u64,
    pub static_image_us: u64,
    pub static_image_max_us: u64,
    pub static_fetch_us: u64,
    pub static_decode_us: u64,
    pub map_pack_images: u64,
}

/// Timings of one static image load (`StreamStats::record_static`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct StaticLoad {
    pub total_us: u64,
    pub fetch_us: u64,
    pub decode_us: u64,
    pub from_map_pack: bool,
}

/// How a generated frame was made (`StreamStats`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FramePath {
    Xsf,
    Sheet,
    Streamed,
}

impl StreamStats {
    /// Count one generated frame's load time.
    pub fn record_frame(&mut self, path: FramePath, us: u64) {
        let (count, total, max) = match path {
            FramePath::Xsf => (&mut self.xsf_frames, &mut self.xsf_frame_us, &mut self.xsf_frame_max_us),
            FramePath::Sheet => (&mut self.sheet_frames, &mut self.sheet_frame_us, &mut self.sheet_frame_max_us),
            FramePath::Streamed => (
                &mut self.streamed_frames,
                &mut self.streamed_frame_us,
                &mut self.streamed_frame_max_us,
            ),
        };
        *count += 1;
        *total += us;
        *max = (*max).max(us);
    }
}

impl StreamStats {
    /// Count one static image load.
    pub fn record_static(&mut self, load: StaticLoad) {
        self.static_images += 1;
        self.static_image_us += load.total_us;
        self.static_image_max_us = self.static_image_max_us.max(load.total_us);
        self.static_fetch_us += load.fetch_us;
        self.static_decode_us += load.decode_us;
        self.map_pack_images += u64::from(load.from_map_pack);
    }

    /// Share of requests served without touching the network.
    pub fn local_share(&self) -> f64 {
        if self.requests == 0 {
            return 0.0;
        }
        (self.memory_hits + self.coalesced + self.store_hits) as f64 / self.requests as f64
    }
}

/// The render report's `asset_stream` object: the counters plus cache sizes.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct StreamReport {
    #[serde(flatten)]
    pub counters: StreamStats,
    pub local_share: f64,
    pub memory_bytes: u64,
    pub store_bytes: u64,
    pub store_files: u64,
    pub store_enabled: bool,
    /// Bytes of the whole package per the content index, when loaded.
    pub package_bytes: Option<u64>,
    /// The origin serves content index v2 (shards + packs).
    pub packed_origin: bool,
    /// The in-game loading bar (current batch, batches seen).
    pub progress: super::progress::ProgressReport,
}
