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

use super::budget;
use super::stream::{
    gated_fetch, land_flight, persist, persist_batch, state, stored, wait_flight,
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

/// The bytes of `relative` from the origin (memory and store already missed).
pub(super) async fn fetch(relative: &str) -> Result<Vec<u8>, AssetError> {
    // A shard is needed at most once; a lost race for a pack loops again.
    for _ in 0..4 {
        let located = state().locator.locate(relative);
        match located {
            Locate::Url => return gated_fetch(relative, None).await,
            Locate::Missing => return Err(AssetError::MissingFile),
            Locate::NeedShard { directory, shard } => load_shard(&directory, shard).await?,
            Locate::Single { file } => {
                let bytes = gated_fetch(relative, Some(u64::from(file.size))).await?;
                return if budget::run(|| file.matches(&bytes)).await {
                    Ok(bytes)
                } else {
                    Err(AssetError::ReadFailed)
                };
            }
            Locate::Pack {
                directory,
                pack,
                path,
            } => {
                if let Some(bytes) = load_pack(relative, &directory, pack, &path).await? {
                    return Ok(bytes);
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
    let key = shard.cache_key();
    let result = match stored(&key).await {
        Some(bytes) if budget::run(|| state().locator.insert_shard(directory, &bytes)).await => {
            Ok(())
        }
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
    land_flight(&mut state, &path);
    result
}

/// `Some(bytes)` of `relative` from its pack; `None` when another request
/// fetched the pack but `relative` is no longer in memory (evicted).
async fn load_pack(
    relative: &str,
    directory: &str,
    pack: usize,
    path: &str,
) -> Result<Option<Vec<u8>>, AssetError> {
    let role = state().flights.join(path);
    if role == Role::Follow {
        wait_flight(path).await;
        let mut state = state();
        if let Some(bytes) = state.memory.get(relative) {
            state.stats.coalesced += 1;
            return Ok(Some(bytes.as_ref().clone()));
        }
        return match state.failures.get(path) {
            Some(error) => Err(*error),
            None => Ok(None),
        };
    }
    let expected = state().locator.pack_bytes(directory, pack);
    let fetched = gated_fetch(path, expected).await;
    let pack_bytes = match fetched {
        Ok(bytes) => bytes,
        Err(error) => {
            let mut state = state();
            state.failures.insert(path.to_owned(), error);
            land_flight(&mut state, path);
            return Err(error);
        }
    };
    let Some(mut unpacker) = state().locator.unpacker(directory, pack, &pack_bytes) else {
        let mut state = state();
        state
            .failures
            .insert(path.to_owned(), AssetError::ReadFailed);
        land_flight(&mut state, path);
        return Err(AssetError::ReadFailed);
    };

    // Unpack & verify members in small frame-budgeted slices so no single frame
    // absorbs a multi-megabyte pack checksum/copy burst.
    let mut wanted = None;
    let mut to_persist: Vec<(String, Arc<Vec<u8>>)> = Vec::new();
    let mut unpack_failed = false;
    while !unpacker.is_done() {
        let chunk_outcome = budget::run(|| {
            unpacker
                .step(&pack_bytes, UNPACK_STEP_FILES, UNPACK_STEP_BYTES)
                .ok_or(AssetError::ReadFailed)
        })
        .await;
        let Ok(extracted) = chunk_outcome else {
            unpack_failed = true;
            break;
        };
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
                    to_persist.push((key, shared));
                }
            }
        }
    }

    if !unpack_failed {
        state().stats.pack_fetches += 1;
    }

    let result = if unpack_failed {
        Err(AssetError::ReadFailed)
    } else {
        wanted.ok_or(AssetError::ReadFailed)
    };
    {
        let mut state = state();
        match &result {
            Ok(_) => {
                state.failures.remove(path);
            }
            Err(error) => {
                state.failures.insert(path.to_owned(), *error);
            }
        }
        land_flight(&mut state, path);
    }

    // Persist sibling entries asynchronously in batched IndexedDB transactions,
    // yielding across frames so storage I/O never stalls rendering or input.
    if result.is_ok() && !to_persist.is_empty() {
        wasm_bindgen_futures::spawn_local(async move {
            let mut iter = to_persist.into_iter();
            loop {
                let batch: Vec<_> = iter.by_ref().take(PERSIST_BATCH_FILES).collect();
                if batch.is_empty() {
                    break;
                }
                budget::yield_frame().await;
                budget::run(|| persist_batch(batch)).await;
            }
        });
    }

    result.map(Some)
}
