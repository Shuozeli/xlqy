//! The desktop launcher's per-frame split of oversized actor sheets
//! (`package_assets::frames::split`). With `asset-split=on` the index is
//! fetched once at startup; until it has arrived (or when it is missing or
//! of another format) every frame takes the sheet path as before.

use std::sync::{Arc, Mutex};

use crate::package_assets::frames::split::{SplitFrame, SplitIndex, INDEX_RELATIVE};
use crate::package_assets::frames::SpriteFrameKey;

static INDEX: Mutex<Option<Arc<SplitIndex>>> = Mutex::new(None);

/// Start loading `split/index.txt` when the page asks for split frames.
pub(super) fn start() {
    if !crate::runtime_config::page_flags::asset_split_enabled() {
        return;
    }
    wasm_bindgen_futures::spawn_local(async {
        let parsed = match super::stream::file(INDEX_RELATIVE).await {
            Ok(bytes) => std::str::from_utf8(&bytes).ok().and_then(SplitIndex::parse),
            Err(_) => None,
        };
        match parsed {
            Some(index) => {
                super::super::clog(&format!("[assets] split frames for {} sheets", index.len()));
                *INDEX.lock().unwrap_or_else(|p| p.into_inner()) = Some(Arc::new(index));
            }
            None => super::super::clog("[assets] no usable split index: frames from sheets"),
        }
    });
}

/// The split file of `key`'s frame once the index has loaded.
pub(super) fn frame(key: &SpriteFrameKey) -> Option<SplitFrame> {
    let index = INDEX.lock().unwrap_or_else(|p| p.into_inner()).clone()?;
    index.frame(key)
}
