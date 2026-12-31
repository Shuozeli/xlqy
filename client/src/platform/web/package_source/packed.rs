//! The network step of the asset stream on a packed (content index v2)
//! origin: Cloudflare Pages Free cannot hold one URL per file (20,000-file
//! limit, no Range requests), so files the client uses together are served
//! as content-addressed packs and each directory has a small shard placing
//! its files (`package_assets::stream::packed`).
//!
//! Pack unpacking is split into small frame-budgeted slices via `budget::run`
//! and IndexedDB writes are batched in the background (`store::put_batch`) so
//! landing a multi-megabyte pack never freezes the browser main thread.

use std::sync::Arc;

use super::{asset_pack, budget};
use super::stream::{
    gated_fetch, persist, persist_batch, state, stored, wait_flight, LeadFlight,
};
use crate::package_assets::content_index::ShardRef;
use crate::package_assets::stream::flight::Role;
use crate::package_assets::stream::packed::Locate;
use crate::package_assets::AssetError;

/// Maximum unpacked members extracted per `budget::run` step before yielding.
const UNPACK_STEP_FILES: usize = 48;
/// Maximum bytes hashed/copied per `budget::run` step before yielding.
const UNPACK_STEP_BYTES: usize = 1536 * 1024;
/// Siblings persisted per background IndexedDB transaction.
const PERSIST_BATCH_FILES: usize = 24;

/// The bytes of one file and whether the caller should write them to the
/// store (not when they are on this disk already).
pub(super) struct Fetched {
    pub bytes: Vec<u8>,
    pub persist: bool,
}

impl Fetched {
    fn downloaded(bytes: Vec<u8>) -> Self {
        Self { bytes, persist: true }
    }

    fn on_disk(bytes: Vec<u8>) -> Self {
        Self { bytes, persist: false }
    }
}

/// The bytes of `relative` from the player's imported resource pack or the
/// origin (memory and store already missed).
pub(super) async fn fetch(relative: &str) -> Result<Fetched, AssetError> {
    // A shard is needed at most once; a lost race for a pack loops again.
    for _ in 0..4 {
        let located = state().locator.locate(relative);
        match located {
            Locate::Url => return gated_fetch(relative, None).await.map(Fetched::downloaded),
            Locate::Missing => return Err(AssetError::MissingFile),
            Locate::NeedShard { directory, shard } => load_shard(&directory, shard).await?,
            Locate::Single { file } => {
                if let Some(bytes) = asset_pack::read(relative).await {
                    if budget::run(|| file.matches(&bytes)).await {
                        return Ok(Fetched::on_disk(bytes));
                    }
                    asset_pack::stale();
                }
                let bytes = gated_fetch(relative, Some(u64::from(file.size))).await?;
                return if budget::run(|| file.matches(&bytes)).await {
                    Ok(Fetched::downloaded(bytes))
                } else {
                    Err(AssetError::ReadFailed)
                };
            }
            Locate::Pack {
                directory,
                pack,
                path,
            } => {
                if let Some(fetched) = load_pack(relative, &directory, pack, &path).await? {
                    return Ok(fetched);
                }
            }
        }
    }
    Err(AssetError::ReadFailed)
}

async fn load_shard(directory: &str, shard: ShardRef) -> Result<(), AssetError> {
    let path = shard.path();
    let role = state().flights.join(&path);
    if role == Role::Follow {
        wait_flight(&path).await;
        let state = state();
        if state.locator.has_shard(directory) {
            return Ok(());
        }
        return Err(state
            .failures
            .get(&path)
            .copied()
            .unwrap_or(AssetError::ReadFailed));
    }
    let _flight = LeadFlight(&path);
    let key = shard.cache_key();
    let result = match stored(&key).await {
        Some(bytes) if budget::run(|| state().locator.insert_shard(directory, &bytes)).await => {
            Ok(())
        }
        _ if imported_shard(directory, &path).await => Ok(()),
        _ => match gated_fetch(&path, Some(u64::from(shard.bytes))).await {
            Ok(bytes) => {
                state().stats.shard_fetches += 1;
                if budget::run(|| state().locator.insert_shard(directory, &bytes)).await {
                    persist(key, &bytes);
                    Ok(())
                } else {
                    Err(AssetError::ReadFailed)
                }
            }
            Err(error) => Err(error),
        },
    };
    let mut state = state();
    match result {
        Ok(()) => {
            state.failures.remove(&path);
        }
        Err(error) => {
            state.failures.insert(path.clone(), error);
        }
    }
    result
}

/// The shard from the player's imported resource pack.
async fn imported_shard(directory: &str, path: &str) -> bool {
    let Some(bytes) = asset_pack::read(path).await else {
        return false;
    };
    let inserted = budget::run(|| state().locator.insert_shard(directory, &bytes)).await;
    if !inserted {
        asset_pack::stale();
    }
    inserted
}

/// `Some(bytes)` of `relative` from its pack; `None` when another request
/// fetched the pack but `relative` is no longer in memory (evicted).
async fn load_pack(
    relative: &str,
    directory: &str,
    pack: usize,
    path: &str,
) -> Result<Option<Fetched>, AssetError> {
    let role = state().flights.join(path);
    if role == Role::Follow {
        wait_flight(path).await;
        let mut state = state();
        if let Some(bytes) = state.memory.get(relative) {
            state.stats.coalesced += 1;
            // The leader wrote the pack's other files to the store.
            return Ok(Some(Fetched::on_disk(bytes.as_ref().clone())));
        }
        return match state.failures.get(path) {
            Some(error) => Err(*error),
            None => Ok(None),
        };
    }
    let _flight = LeadFlight(path);
    if let Some(bytes) = asset_pack::read(path).await {
        if let Some(unpacked) = unpack(relative, directory, pack, &bytes).await {
            state().failures.remove(path);
            return Ok(Some(Fetched::on_disk(unpacked.wanted)));
        }
        asset_pack::stale();
    }
    let expected = state().locator.pack_bytes(directory, pack);
    let result = match gated_fetch(path, expected).await {
        Ok(bytes) => {
            let unpacked = unpack(relative, directory, pack, &bytes).await;
            state().stats.pack_fetches += u64::from(unpacked.is_some());
            unpacked.ok_or(AssetError::ReadFailed)
        }
        Err(error) => Err(error),
    };
    let Unpacked { wanted, siblings } = match result {
        Ok(unpacked) => {
            state().failures.remove(path);
            unpacked
        }
        Err(error) => {
            state().failures.insert(path.to_owned(), error);
            return Err(error);
        }
    };

    // Persist sibling entries asynchronously in batched IndexedDB transactions,
    // yielding across frames so storage I/O never stalls rendering or input.
    if !siblings.is_empty() {
        wasm_bindgen_futures::spawn_local(async move {
            let mut iter = siblings.into_iter();
            loop {
                let batch: Vec<_> = iter.by_ref().take(PERSIST_BATCH_FILES).collect();
                if batch.is_empty() {
                    break;
                }
                budget::yield_frame().await;
                budget::run_in(budget::Lane::Background, || persist_batch(batch)).await;
            }
        });
    }

    Ok(Some(Fetched::downloaded(wanted)))
}

struct Unpacked {
    /// The file asked for.
    wanted: Vec<u8>,
    /// The other files (now in memory) the store does not have yet.
    siblings: Vec<(String, Arc<Vec<u8>>)>,
}

/// Verify and unpack `bytes` as one pack of `directory`, in small
/// frame-budgeted slices so no single frame absorbs a multi-megabyte pack
/// checksum/copy burst. `None`: not the pack the shard names.
async fn unpack(relative: &str, directory: &str, pack: usize, bytes: &[u8]) -> Option<Unpacked> {
    let mut unpacker = state().locator.unpacker(directory, pack, bytes)?;
    let mut wanted = None;
    let mut siblings = Vec::new();
    while !unpacker.is_done() {
        let extracted =
            budget::run(|| unpacker.step(bytes, UNPACK_STEP_FILES, UNPACK_STEP_BYTES)).await?;
        let mut state = state();
        for (member, bytes) in extracted {
            if member == relative {
                wanted = Some(bytes);
                continue; // the caller keeps and persists its own file
            }
            state.stats.unpacked_files += 1;
            let shared = Arc::new(bytes);
            let evicted = state.memory.insert(member.clone(), Arc::clone(&shared));
            state.stats.memory_evictions += evicted as u64;
            if let Some(key) = state.index.as_ref().and_then(|index| index.cache_key(&member)) {
                if !state.ledger.contains(&key) {
                    siblings.push((key, shared));
                }
            }
        }
    }
    Some(Unpacked { wanted: wanted?, siblings })
}
