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
}

impl StreamStats {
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
