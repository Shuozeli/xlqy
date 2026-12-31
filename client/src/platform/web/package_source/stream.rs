//! The browser/Electron asset stream: every package file the client draws
//! (tiles, scene images, actor sheets, UI, typed map frames) is fetched here,
//! strictly when a renderer asks for it.
//!
//! Order of answers: in-memory LRU -> the running fetch of the same file
//! (coalesced via event-driven wakers, zero polling timers) -> the persistent
//! IndexedDB store (opened asynchronously in the background so startup never
//! stalls) -> the player's imported resource pack, if any (`asset_pack`) ->
//! the static origin, through an event-driven concurrency gate and
//! bounded retry policy.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, LazyLock, Mutex};
use std::task::{Context, Poll};

use super::{packed, store};
pub(super) use super::flight_wait::{wait_flight, LeadFlight};
pub use super::stream_init::{file_after_store, is_ready, warm_up};
use super::stream_init::ensure_ready;
pub(super) use super::stream_io::{gated_fetch, persist, persist_batch, stored};
use crate::package_assets::content_index::ContentIndex;
use crate::package_assets::stream::flight::{Flights, Gate, Role};
use crate::package_assets::stream::ledger::Ledger;
use crate::package_assets::stream::silence::Silence;
use crate::package_assets::stream::lru::ByteLru;
use crate::package_assets::stream::packed::Locator;
use crate::package_assets::stream::progress::{Progress, ProgressReport, ProgressView};
use crate::package_assets::stream::stats::{StreamReport, StreamStats};
use crate::package_assets::stream::waiters::{KeyedWaiters, WaiterList};
use crate::package_assets::AssetError;

/// Fetched files kept in memory (sheets, tiles, map frames).
const MEMORY_BYTES: usize = 96 * 1024 * 1024;
/// Persistent store budget; least recently used files go first.
const STORE_BYTES: u64 = 512 * 1024 * 1024;
/// Concurrent fetches: 48 from the desktop shell's local content (when its
/// direct-read bridge is missing), 16 from a remote origin.
const MAX_IN_FLIGHT_REMOTE: usize = 16;
const MAX_IN_FLIGHT_LOCAL: usize = 48;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Phase {
    Cold,
    Starting,
    Ready,
}

pub(super) struct State {
    pub(super) phase: Phase,
    pub(super) memory: ByteLru,
    /// Running fetches of files, shards (`index/...`) and packs
    /// (`packs/...`); the exporter keeps those roots free of assets.
    pub(super) flights: Flights,
    pub(super) gate: Gate,
    pub(super) ready_waiters: WaiterList,
    pub(super) gate_waiters: WaiterList,
    pub(super) flight_waiters: KeyedWaiters,
    pub(super) ledger: Ledger,
    pub(super) silence: Silence,
    pub(super) index: Option<Arc<ContentIndex>>,
    pub(super) locator: Locator,
    /// The last failure of a fetch whose followers were waiting on it.
    pub(super) failures: HashMap<String, AssetError>,
    pub(super) stats: StreamStats,
    /// Network fetches of the current batch (the in-game loading bar).
    pub(super) progress: Progress,
    /// The persistent store has opened, failed or is off.
    pub(super) store_settled: bool,
    pub(super) store_waiters: WaiterList,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| {
    Mutex::new(State {
        phase: Phase::Cold,
        memory: ByteLru::new(MEMORY_BYTES),
        flights: Flights::default(),
        gate: Gate::new(if platform().local_content() { MAX_IN_FLIGHT_LOCAL } else { MAX_IN_FLIGHT_REMOTE }),
        ready_waiters: WaiterList::default(),
        gate_waiters: WaiterList::default(),
        flight_waiters: KeyedWaiters::default(),
        ledger: Ledger::new(STORE_BYTES),
        silence: Silence::default(),
        index: None,
        locator: Locator::default(),
        failures: HashMap::new(),
        stats: StreamStats::default(),
        progress: Progress::default(),
        store_settled: false,
        store_waiters: WaiterList::default(),
    })
});

pub(super) fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(super) fn platform() -> crate::runtime_config::platform::Platform {
    crate::runtime_config::platform::current()
}

pub(super) fn base() -> &'static str {
    crate::runtime_config::asset_urls::static_origin()
}

pub(super) fn now_ms() -> u64 {
    js_sys::Date::now() as u64
}

pub(super) struct GateAcquire;

impl Future for GateAcquire {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut state = state();
        if state.gate.try_enter() {
            state.stats.in_flight = state.gate.active() as u64;
            state.stats.peak_in_flight = state.gate.peak() as u64;
            return Poll::Ready(());
        }
        state.gate_waiters.push(cx.waker().clone());
        Poll::Pending
    }
}

/// Persistent copy, network otherwise; writes what it fetched to the store.
/// The desktop shell's local content is read from disk instead.
async fn lead(relative: &str) -> Result<Arc<Vec<u8>>, AssetError> {
    if platform().local_content() {
        // The launcher's small-file packs first, then the file itself.
        if let Some(bytes) = super::xsb::member(relative).await {
            return Ok(bytes);
        }
        if let Some(result) = super::local_content::read(relative).await {
            {
                let mut state = state();
                state.stats.fetches += 1;
                if let Ok(bytes) = &result {
                    state.stats.fetched_bytes += bytes.len() as u64;
                }
            }
            if matches!(result, Err(AssetError::ReadFailed)) {
                crate::runtime::crash_report::asset_failed(relative, "local read failed");
            }
            return result.map(Arc::new);
        }
    }
    ensure_ready().await;
    let key = state().index.as_ref().and_then(|index| index.cache_key(relative));
    if let Some(key) = key.as_ref() {
        if let Some(bytes) = stored(key).await {
            return Ok(Arc::new(bytes));
        }
    }
    let fetched = packed::fetch(relative).await?;
    if let Some(key) = key.filter(|_| fetched.persist) {
        persist(key, &fetched.bytes);
    }
    Ok(Arc::new(fetched.bytes))
}

/// One package file (`assets/`-relative), fetched at most once at a time.
pub async fn file(relative: &str) -> Result<Arc<Vec<u8>>, AssetError> {
    state().stats.requests += 1;
    let mut followed = false;
    loop {
        let role = {
            let mut state = state();
            if let Some(bytes) = state.memory.get(relative) {
                if followed {
                    state.stats.coalesced += 1;
                } else {
                    state.stats.memory_hits += 1;
                }
                return Ok(bytes);
            }
            if followed {
                if let Some(error) = state.failures.get(relative) {
                    return Err(*error);
                }
            }
            state.flights.join(relative)
        };
        match role {
            Role::Follow => {
                followed = true;
                wait_flight(relative).await;
            }
            Role::Lead => {
                let _flight = LeadFlight(relative);
                let result = lead(relative).await;
                let mut state = state();
                match &result {
                    Ok(bytes) => {
                        state.failures.remove(relative);
                        let evicted = state.memory.insert(relative.to_owned(), Arc::clone(bytes));
                        state.stats.memory_evictions += evicted as u64;
                    }
                    Err(error) => {
                        state.stats.failures += 1;
                        state.failures.insert(relative.to_owned(), *error);
                    }
                }
                return result;
            }
        }
    }
}

/// Warm memory (and the store) with a likely-next file; errors are ignored.
pub fn prefetch(relative: String) {
    state().stats.prefetches += 1;
    wasm_bindgen_futures::spawn_local(async move {
        let _ = file(&relative).await;
    });
}

/// `asset_stream` in the render report.
pub fn report() -> StreamReport {
    let state = state();
    StreamReport {
        counters: state.stats,
        local_share: state.stats.local_share(),
        memory_bytes: state.memory.bytes() as u64,
        store_bytes: state.ledger.total(),
        store_files: state.ledger.len() as u64,
        store_enabled: store::kept().is_some(),
        package_bytes: state.index.as_ref().map(|index| index.total_bytes),
        packed_origin: state.locator.is_packed(),
        progress: ProgressReport {
            enabled: crate::runtime_config::page_flags::asset_progress_enabled(),
            visible: state.progress.clone().view(now_ms()),
            batches: state.progress.batches(),
            last_batch: state.progress.last(),
        },
    }
}

/// The in-game loading bar for this frame (`None`: hidden).
pub fn progress() -> Option<ProgressView> {
    crate::runtime_config::page_flags::asset_progress_enabled()
        .then(|| state().progress.view(now_ms()))
        .flatten()
}
