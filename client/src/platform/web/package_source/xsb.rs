//! The desktop launcher's small-file packs (`package_assets::xsb`) on the
//! shell's local content. The list is read once, by the first request
//! (straight from disk: this runs inside the stream's own reads). A
//! listed file's pack is read once (one read for a whole family of images),
//! every member goes into the stream's memory cache like the members of a
//! web pack, and the pack itself is not kept: a member evicted later reads
//! the pack again. A file that is not listed, or whose pack is missing or
//! invalid, is read as its own file.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use crate::package_assets::stream::flight::Role;
use crate::package_assets::xsb::{XsbList, XsbPack, DIR_PREFIX, LIST_RELATIVE};

use super::stream::{land_flight, state, wait_flight};
use super::{budget, local_content};

/// `None` until the list was read; then the list, or `None` without one.
static LIST: Mutex<Option<Option<Arc<XsbList>>>> = Mutex::new(None);
/// Packs that could not be read or parsed (their members are read loose).
static BROKEN: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn known_list() -> Option<Option<Arc<XsbList>>> {
    LIST.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

async fn list() -> Option<Arc<XsbList>> {
    if let Some(known) = known_list() {
        return known;
    }
    // Concurrent first callers wait for one read of the list.
    if state().flights.join(LIST_RELATIVE) == Role::Follow {
        wait_flight(LIST_RELATIVE).await;
        return known_list().flatten();
    }
    let parsed = match local_content::read(LIST_RELATIVE).await {
        Some(Ok(bytes)) => {
            budget::run(|| std::str::from_utf8(&bytes).ok().and_then(XsbList::parse)).await
        }
        _ => None,
    };
    if let Some(list) = &parsed {
        super::super::clog(&format!(
            "[assets] XSB packs: {} files in {} packs",
            list.len(),
            list.packs()
        ));
    }
    let list = parsed.map(Arc::new);
    *LIST.lock().unwrap_or_else(|p| p.into_inner()) = Some(list.clone());
    land_flight(&mut state(), LIST_RELATIVE);
    list
}

fn broken(path: &str) -> bool {
    BROKEN
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .is_some_and(|set| set.contains(path))
}

fn mark_broken(path: &str) {
    super::super::clog(&format!("[assets] XSB pack {path} unusable: loose files"));
    BROKEN
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get_or_insert_with(HashSet::new)
        .insert(path.to_owned());
}

/// Read and unpack `pack` into the memory cache; `relative`'s bytes.
async fn unpack(pack: &str, relative: &str) -> Option<Arc<Vec<u8>>> {
    let bytes = match local_content::read(pack).await {
        Some(Ok(bytes)) => bytes,
        _ => {
            mark_broken(pack);
            return None;
        }
    };
    let Some(parsed) = budget::run(|| XsbPack::parse(Arc::new(bytes)).ok()).await else {
        mark_broken(pack);
        return None;
    };
    budget::run(|| {
        let mut state = state();
        state.stats.pack_fetches += 1;
        let mut wanted = None;
        for (path, member) in parsed.members() {
            let member = Arc::new(member.to_vec());
            if path == relative {
                wanted = Some(member);
            } else if state.memory.get(path).is_none() {
                state.stats.unpacked_files += 1;
                let evicted = state.memory.insert(path.to_owned(), member);
                state.stats.memory_evictions += evicted as u64;
            }
        }
        wanted
    })
    .await
}

/// The bytes of `relative` from its pack, or `None` (read the file itself).
pub(super) async fn member(relative: &str) -> Option<Arc<Vec<u8>>> {
    if relative.starts_with(DIR_PREFIX) {
        return None;
    }
    let list = list().await?;
    let pack = Arc::clone(list.pack_of(relative)?);
    if broken(&pack) {
        return None;
    }
    // One read per pack at a time: siblings asked meanwhile wait for it and
    // then find themselves in the memory cache.
    let role = state().flights.join(&pack);
    if role == Role::Follow {
        wait_flight(&pack).await;
        let mut state = state();
        let bytes = state.memory.get(relative)?;
        state.stats.coalesced += 1;
        return Some(bytes);
    }
    let bytes = unpack(&pack, relative).await;
    land_flight(&mut state(), &pack);
    bytes
}
