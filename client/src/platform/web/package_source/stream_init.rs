//! Content index and IndexedDB persistent-store startup for `package_source::stream`.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use super::super::deadline::within;
use super::stream::{file, platform, state, Phase};
use super::stream_io::fetch_with_retry;
use super::{budget, startup, store};
use crate::package_assets::content_index::{self, ContentIndex};
use crate::package_assets::stream::packed::Locator;
use crate::package_assets::AssetError;

/// How long a startup file waits for the store to open before it goes to the
/// network; a store that opens later is still used from then on.
const STORE_OPEN_WAIT_MS: i32 = 3_000;

struct ReadyWait;

impl Future for ReadyWait {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut state = state();
        if state.phase == Phase::Ready {
            return Poll::Ready(());
        }
        state.ready_waiters.push(cx.waker().clone());
        Poll::Pending
    }
}

struct StoreWait;

impl Future for StoreWait {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut state = state();
        if state.store_settled {
            return Poll::Ready(());
        }
        state.store_waiters.push(cx.waker().clone());
        Poll::Pending
    }
}

fn settle_store() {
    let mut state = state();
    state.store_settled = true;
    state.store_waiters.wake_all();
}

/// Load the content index once; later callers suspend on `ReadyWait`.
/// IndexedDB opens asynchronously in the background AFTER `Phase::Ready` is
/// published so slow browser storage never stalls the first frame or fetches.
pub(super) async fn ensure_ready() {
    let first = {
        let mut state = state();
        match state.phase {
            Phase::Ready => return,
            Phase::Starting => false,
            Phase::Cold => {
                state.phase = Phase::Starting;
                true
            }
        }
    };
    if !first {
        ReadyWait.await;
        return;
    }
    startup::stage("index");
    let loaded_index = load_index().await;
    if let Some(index) = loaded_index.as_ref() {
        let mut state = state();
        state.locator = Locator::new(Some(Arc::clone(index)));
        state.index = Some(Arc::clone(index));
    }
    {
        let mut state = state();
        state.phase = Phase::Ready;
        state.ready_waiters.wake_all();
    }
    startup::stage("start");
    match loaded_index {
        Some(index) if crate::runtime_config::page_flags::asset_store_enabled() => {
            wasm_bindgen_futures::spawn_local(async move {
                let opened = async move { start_store(&index).await };
                if within(STORE_OPEN_WAIT_MS, opened).await.is_none() {
                    super::super::clog("[assets] IndexedDB does not answer: not waiting for it");
                }
                settle_store();
            });
        }
        _ => settle_store(),
    }
}

/// [`file`] once the persistent store settled: a file needed at startup
/// (the login catalogue) is then read from and written to the store.
pub async fn file_after_store(relative: &str) -> Result<Arc<Vec<u8>>, AssetError> {
    ensure_ready().await;
    StoreWait.await;
    file(relative).await
}

/// Start loading the content index at startup (the page's 加载资源索引
/// stage), before the first renderer asks for a file.
pub fn warm_up() {
    wasm_bindgen_futures::spawn_local(ensure_ready());
}

/// The content index has been loaded (or found missing).
pub fn is_ready() -> bool {
    state().phase == Phase::Ready
}

async fn load_index() -> Option<Arc<ContentIndex>> {
    // The desktop shell's local content is a plain directory: no index.
    if platform().local_content() {
        return None;
    }
    let meta = crate::runtime_config::meta(content_index::file_name::INDEX_META);
    let file = match content_index::file_name::index_file(meta.as_deref()) {
        Ok(file) => file.to_owned(),
        Err(bad) => {
            super::super::clog(&format!("[assets] bad content index meta {bad:?}: per-file URLs"));
            return None;
        }
    };
    let Ok(bytes) = fetch_with_retry(&file, None).await else {
        super::super::clog("[assets] no content index: per-file URLs, persistent store off");
        return None;
    };
    match budget::run(|| content_index::decode(&bytes)).await {
        Ok(index) => Some(Arc::new(index)),
        Err(error) => {
            super::super::clog(&format!("[assets] {error}: per-file URLs, persistent store off"));
            None
        }
    }
}

async fn start_store(index: &Arc<ContentIndex>) {
    let Ok(database) = store::open().await else {
        super::super::clog("[assets] IndexedDB unavailable: persistent store off");
        return;
    };
    let entries = store::entries(&database).await.unwrap_or_default();
    let doomed = budget::run(|| {
        let mut state = state();
        for (key, bytes, used) in entries {
            state.ledger.record(key, bytes, used);
        }
        let doomed = state.ledger.evictions(|key| index.is_current(key));
        state.stats.store_evictions += doomed.len() as u64;
        doomed
    })
    .await;
    let _ = store::delete(&database, &doomed);
    store::keep(database);
}
