//! Accounting behind the in-game asset loading bar: which network fetches of
//! the stream (packs, shards, single files) belong to the current batch, how
//! far it is in requests and bytes, and when the bar hides again.
//!
//! A batch starts with the first fetch after the stream has been idle for
//! [`LINGER_MS`] (a map change, a burst of new actors) and keeps every fetch
//! that starts before it settles, so short gaps between fetches do not
//! restart the count. The finished batch stays visible for [`LINGER_MS`]
//! (the bar shows it complete), then the view is `None` and the next fetch
//! starts a new batch from zero. Answers from memory or the persistent store
//! never reach this accounting: only real downloads move the bar.

/// How long a finished batch stays on screen, and how long the stream must
/// be idle before a new fetch starts a new batch.
pub const LINGER_MS: u64 = 600;

/// The speed of a batch means little before it has run this long, and a
/// shorter rest is not worth telling.
const RATE_MIN_MS: u64 = 3_000;
const LEFT_MIN_SECONDS: u64 = 5;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize)]
pub struct Batch {
    /// Fetches started / finished (successfully or not) in this batch.
    pub requests: u32,
    pub finished: u32,
    pub failed: u32,
    /// Fetches whose size was known up front (shard, pack or single file of
    /// a packed origin), and the sum of those sizes.
    pub sized: u32,
    pub expected_bytes: u64,
    /// Bytes of finished fetches as counted for the bar: the known size, or
    /// the received length of an unsized fetch.
    pub done_bytes: u64,
    /// Bytes actually received.
    pub received_bytes: u64,
}

/// What the bar draws (owned by `runtime`, which hands it to the screen UI).
pub use crate::runtime::asset_loading::ProgressView;

#[derive(Clone, Debug, Default)]
pub struct Progress {
    batch: Batch,
    active: u32,
    /// When the batch started.
    since: u64,
    /// When `active` last dropped to zero.
    idle_since: Option<u64>,
    /// Batches started so far, and the last one that settled (render report).
    batches: u64,
    last: Option<Batch>,
}

impl Progress {
    /// Close the batch when it has been idle for the linger time.
    fn settle(&mut self, now_ms: u64) {
        let settled = self.active == 0
            && self
                .idle_since
                .is_some_and(|since| now_ms.saturating_sub(since) >= LINGER_MS);
        if settled && self.batch.requests > 0 {
            self.last = Some(std::mem::take(&mut self.batch));
            self.idle_since = None;
        }
    }

    /// A network fetch starts; `expected` is its size when known.
    pub fn start(&mut self, now_ms: u64, expected: Option<u64>) {
        self.settle(now_ms);
        if self.batch.requests == 0 {
            self.batches += 1;
            self.since = now_ms;
        }
        self.batch.requests += 1;
        if let Some(bytes) = expected {
            self.batch.sized += 1;
            self.batch.expected_bytes += bytes;
        }
        self.active += 1;
        self.idle_since = None;
    }

    /// A fetch started with [`Progress::start`] ended (`received` bytes on
    /// success, `None` when it failed for good).
    pub fn finish(&mut self, now_ms: u64, expected: Option<u64>, received: Option<u64>) {
        self.batch.finished += 1;
        match received {
            Some(bytes) => {
                self.batch.received_bytes += bytes;
                self.batch.done_bytes += expected.unwrap_or(bytes);
            }
            None => {
                self.batch.failed += 1;
                self.batch.done_bytes += expected.unwrap_or(0);
            }
        }
        self.active = self.active.saturating_sub(1);
        if self.active == 0 {
            self.idle_since = Some(now_ms);
        }
    }

    /// The bar for this frame; `None` (hidden) when nothing is loading and
    /// the last batch has lingered long enough.
    pub fn view(&mut self, now_ms: u64) -> Option<ProgressView> {
        self.settle(now_ms);
        let batch = self.batch;
        if batch.requests == 0 {
            return None;
        }
        let total_bytes = (batch.sized == batch.requests && batch.expected_bytes > 0)
            .then_some(batch.expected_bytes);
        let fraction = match total_bytes {
            Some(total) => batch.done_bytes as f32 / total as f32,
            None => batch.finished as f32 / batch.requests as f32,
        };
        Some(ProgressView {
            in_flight: self.active,
            finished: batch.finished,
            requests: batch.requests,
            failed: batch.failed,
            received_bytes: batch.received_bytes,
            total_bytes,
            fraction: fraction.clamp(0.0, 1.0),
            seconds_left: total_bytes.and_then(|total| {
                seconds_left(total, batch.done_bytes, now_ms.saturating_sub(self.since))
            }),
        })
    }

    pub fn batches(&self) -> u64 {
        self.batches
    }

    pub fn last(&self) -> Option<Batch> {
        self.last
    }
}

/// How long the rest of `total` takes at the speed of `done` in `elapsed_ms`.
fn seconds_left(total: u64, done: u64, elapsed_ms: u64) -> Option<u32> {
    if done == 0 || elapsed_ms < RATE_MIN_MS {
        return None;
    }
    let seconds = total.saturating_sub(done).saturating_mul(elapsed_ms) / done / 1_000;
    (seconds >= LEFT_MIN_SECONDS).then(|| u32::try_from(seconds).unwrap_or(u32::MAX))
}

/// The render report's `asset_stream.progress`: what the bar shows now and
/// the batches seen, so browser tests can assert the bar from the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct ProgressReport {
    /// Whether this page draws the bar at all (`asset-progress=off` in the
    /// Electron shell's bundled mode, where every file is local).
    pub enabled: bool,
    pub visible: Option<ProgressView>,
    pub batches: u64,
    pub last_batch: Option<Batch>,
}
