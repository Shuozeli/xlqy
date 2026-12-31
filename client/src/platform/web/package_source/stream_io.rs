//! The asset stream's two slow tiers: the static origins (through the
//! event-driven concurrency gate with bounded retry and mirror fallback)
//! and the persistent IndexedDB store with its byte-budget ledger.
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use super::budget::sleep_ms;
use super::fetch::{get, Fetched};
use super::store;
use super::super::deadline::within;
use super::stream::{base, now_ms, state, GateAcquire};
use crate::package_assets::stream::origins::{deadline_ms, Origins};
use crate::package_assets::stream::retry::{next_delay, Outcome};
use crate::package_assets::{file_url, AssetError};

/// The page origin and its mirrors, and which one answers next.
static ORIGINS: LazyLock<Mutex<Origins>> = LazyLock::new(|| {
    Mutex::new(Origins::new(
        base(),
        crate::runtime_config::asset_urls::mirror_origins(),
    ))
});

fn origins() -> MutexGuard<'static, Origins> {
    ORIGINS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `relative` (under `assets/`) from the static origins: each attempt has a
/// deadline, a transient failure retries with growing delays and moves to
/// the next origin (`origins`), so a broken CDN path falls back to a mirror.
pub(super) async fn fetch_with_retry(
    relative: &str,
    expected: Option<u64>,
) -> Result<Vec<u8>, AssetError> {
    let started = now_ms();
    let deadline = deadline_ms(expected);
    let mut attempt = 0;
    loop {
        let origin = origins().pick(attempt, started);
        let url = file_url(origins().base(origin), relative);
        state().stats.fetches += 1;
        if origin != 0 {
            state().stats.mirror_fetches += 1;
        }
        let outcome = match get(&url, deadline).await {
            Fetched::Bytes(bytes) => {
                state().stats.fetched_bytes += bytes.len() as u64;
                origins().succeeded(origin, now_ms());
                return Ok(bytes);
            }
            Fetched::Failed(outcome) => origins().outcome_for_retry(origin, outcome),
        };
        match next_delay(outcome, attempt) {
            Some(delay) => {
                state().stats.retries += 1;
                sleep_ms(delay as i32).await;
                attempt += 1;
            }
            None => {
                // A 404 can be an optional file; only real failures report.
                if outcome != Outcome::Missing {
                    crate::runtime::crash_report::asset_failed(&url, "read failed");
                }
                return Err(match outcome {
                    Outcome::Missing => AssetError::MissingFile,
                    _ => AssetError::ReadFailed,
                });
            }
        }
    }
}

/// One `assets/`-relative path from the origin, through the event-driven gate;
/// `expected` is its size when the packed index knows it (loading bar).
pub(super) async fn gated_fetch(
    relative: &str,
    expected: Option<u64>,
) -> Result<Vec<u8>, AssetError> {
    // Typed map frames (`maps/*.fbs`) define the entire world grid and scene;
    // never stall them behind 48 sprite/UI fetches at the concurrency gate.
    if relative.starts_with("maps/") && relative.ends_with(".fbs") {
        state().progress.start(now_ms(), expected);
        let fetched = fetch_with_retry(relative, expected).await;
        let received = fetched.as_ref().ok().map(|bytes| bytes.len() as u64);
        state().progress.finish(now_ms(), expected, received);
        return fetched;
    }
    state().progress.start(now_ms(), expected);
    GateAcquire.await;
    let fetched = fetch_with_retry(relative, expected).await;
    {
        let mut state = state();
        state.gate.leave();
        state.stats.in_flight = state.gate.active() as u64;
        let received = fetched.as_ref().ok().map(|bytes| bytes.len() as u64);
        state.progress.finish(now_ms(), expected, received);
        state.gate_waiters.wake_one();
    }
    fetched
}

/// A persisted entry by key (a file or a shard), refreshing its last use.
/// `None` also when the store takes too long: then the network is asked, and
/// a store that stays silent is given up (`silence`).
pub(super) async fn stored(key: &str) -> Option<Vec<u8>> {
    let database = store::kept()?;
    if !state().ledger.contains(key) {
        return None;
    }
    let (from, wanted) = (database.clone(), key.to_owned());
    let (asked, wait) = (now_ms(), state().silence.wait_ms());
    let read = within(wait, async move {
        let bytes = store::get(&from, &wanted).await;
        state().silence.answered();
        bytes
    })
    .await;
    if read.is_none() {
        if state().silence.unanswered(asked, now_ms()) {
            super::super::clog("[assets] IndexedDB stopped answering: persistent store off");
            store::give_up();
        }
        return None;
    }
    if let Some(bytes) = read.flatten() {
        let mut state = state();
        state.stats.store_hits += 1;
        state.ledger.touch(key, now_ms());
        let _ = store::touch(&database, key, bytes.len() as u64, now_ms());
        return Some(bytes);
    }
    state().ledger.forget(key);
    None
}

/// Write an entry to the store when it is open and the ledger admits it.
pub(super) fn persist(key: String, bytes: &[u8]) {
    let Some(database) = store::kept() else {
        return;
    };
    let doomed = {
        let mut state = state();
        if !state.ledger.admits(bytes.len() as u64) {
            return;
        }
        state
            .ledger
            .record(key.clone(), bytes.len() as u64, now_ms());
        let index = state.index.clone();
        let doomed = state
            .ledger
            .evictions(|key| index.as_ref().is_some_and(|index| index.is_current(key)));
        state.stats.stored += 1;
        state.stats.store_evictions += doomed.len() as u64;
        doomed
    };
    if store::put(&database, &key, bytes, now_ms()).is_err() {
        state().ledger.forget(&key);
    }
    let _ = store::delete(&database, &doomed);
}

/// Persist a batch of already-unpacked files in ONE IndexedDB transaction and
/// ONE eviction pass, avoiding main-thread stalls on pack arrival.
pub(super) fn persist_batch(entries: Vec<(String, Arc<Vec<u8>>)>) {
    let Some(database) = store::kept() else {
        return;
    };
    if entries.is_empty() {
        return;
    }
    let now = now_ms();
    let (accepted, doomed) = {
        let mut state = state();
        let mut accepted = Vec::with_capacity(entries.len());
        for (key, bytes) in entries {
            if state.ledger.contains(&key) || !state.ledger.admits(bytes.len() as u64) {
                continue;
            }
            state.ledger.record(key.clone(), bytes.len() as u64, now);
            state.stats.stored += 1;
            accepted.push((key, bytes));
        }
        if accepted.is_empty() {
            return;
        }
        let index = state.index.clone();
        let doomed = state
            .ledger
            .evictions(|key| index.as_ref().is_some_and(|index| index.is_current(key)));
        state.stats.store_evictions += doomed.len() as u64;
        (accepted, doomed)
    };
    if store::put_batch(&database, &accepted, now).is_err() {
        let mut state = state();
        for (key, _) in &accepted {
            state.ledger.forget(key);
        }
    }
    let _ = store::delete(&database, &doomed);
}
