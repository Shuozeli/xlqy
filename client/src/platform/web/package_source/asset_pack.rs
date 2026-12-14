//! The player's imported resource pack (资源包; client/web/asset_pack.js owns
//! the file format, the import panel and the browser storage).
//!
//! The asset stream asks here before it goes to the network, by the static
//! origin's own paths (packs, shards, single files). An answer is only a
//! candidate: the caller checks it against the content index like a download
//! and fetches the file when it does not match, so a pack of another release
//! costs downloads, never wrong pictures. Nothing read here is written to the
//! IndexedDB asset cache: it is on this disk already.

use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::JsCast;

use super::stream::state;
use crate::package_assets::MAX_ASSET_BYTES;

#[wasm_bindgen(inline_js = r#"
const pack = () => globalThis.xlqyAssetPack || null;
export function xlqy_asset_pack_offered() { return pack() !== null; }
export function xlqy_asset_pack_read(path) {
  const api = pack();
  return api ? api.read(path) : Promise.resolve(null);
}
export function xlqy_asset_pack_open() { const api = pack(); if (api) api.open(); }
"#)]
extern "C" {
    fn xlqy_asset_pack_offered() -> bool;
    fn xlqy_asset_pack_read(path: &str) -> js_sys::Promise;
    fn xlqy_asset_pack_open();
}

/// Whether this page offers the import (desktop browsers; not Electron).
pub(crate) fn offered() -> bool {
    static OFFERED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(xlqy_asset_pack_offered);
    *OFFERED
}

/// Show the import panel over the game.
pub(crate) fn open_panel() {
    xlqy_asset_pack_open();
}

/// The unchecked bytes of `assets/<path>` from the imported pack.
pub(super) async fn read(path: &str) -> Option<Vec<u8>> {
    if !offered() {
        return None;
    }
    let value = wasm_bindgen_futures::JsFuture::from(xlqy_asset_pack_read(path)).await.ok()?;
    let array = value.dyn_into::<js_sys::Uint8Array>().ok()?;
    if array.length() as usize > MAX_ASSET_BYTES {
        return None;
    }
    let mut state = state();
    state.stats.imported_files += 1;
    state.stats.imported_bytes += u64::from(array.length());
    Some(array.to_vec())
}

/// A file of the pack did not match the content index (another release).
pub(super) fn stale() {
    state().stats.imported_stale += 1;
}
