//! Desktop local content: package files read straight from the installed
//! content directory through the Electron shell's preload bridge
//! (`window.xlqyDesktop`, desktop/electron/preload.js), instead of `fetch`
//! through the shell's `protocol.handle` origin.
//!
//! Reads asked for in the same JavaScript turn (a burst of renderers on one
//! frame) go to the shell as one batch. There is no retry, mirror, content
//! index, IndexedDB or loading bar: a file is on disk or it is missing.
//! Without the bridge (an older shell, a browser tab) every call answers
//! `None` and the stream fetches as before.

use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::{JsCast, JsValue};

use crate::package_assets::{AssetError, MAX_ASSET_BYTES};

#[wasm_bindgen(inline_js = r#"
// Batched reads: every request of one JavaScript turn shares one IPC call.
const MAX_BATCH = 64;
let queue = null;

function bridge() {
  const api = globalThis.xlqyDesktop;
  return api && typeof api.readContent === "function" ? api : null;
}

export function xlqy_local_content_available() {
  return bridge() !== null;
}

function send(api, jobs) {
  if (jobs.length === 1 || typeof api.readContentBatch !== "function") {
    for (const job of jobs) api.readContent(job.path).then(job.resolve, job.reject);
    return;
  }
  api.readContentBatch(jobs.map((job) => job.path)).then((list) => {
    if (!Array.isArray(list) || list.length !== jobs.length) {
      for (const job of jobs) job.reject(new Error("bad batch answer"));
      return;
    }
    jobs.forEach((job, i) => job.resolve(list[i]));
  }, (error) => {
    for (const job of jobs) job.reject(error);
  });
}

function flush() {
  const jobs = queue;
  queue = null;
  const api = bridge();
  for (let i = 0; i < jobs.length; i += MAX_BATCH) send(api, jobs.slice(i, i + MAX_BATCH));
}

// Resolves to a Uint8Array, or null when the file is missing or refused;
// rejects when the shell answers no reads at all (remote-asset mode).
export function xlqy_local_content_read(path) {
  if (queue === null) {
    queue = [];
    queueMicrotask(flush);
  }
  return new Promise((resolve, reject) => queue.push({ path, resolve, reject }));
}

export function xlqy_local_block_frames_available() {
  const api = bridge();
  return api !== null && typeof api.readBlockFrame === "function";
}

// Resolves to the unpacked frame, or null when it is missing or damaged.
export function xlqy_local_block_frame(path, column, row) {
  return bridge().readBlockFrame(path, column, row);
}
"#)]
extern "C" {
    fn xlqy_local_block_frames_available() -> bool;
    fn xlqy_local_block_frame(path: &str, column: u32, row: u32) -> js_sys::Promise;
    fn xlqy_local_content_available() -> bool;
    fn xlqy_local_content_read(path: &str) -> js_sys::Promise;
}

/// Whether the shell's bridge is on this page.
pub(super) fn available() -> bool {
    static AVAILABLE: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(xlqy_local_content_available);
    *AVAILABLE
}

/// The bytes of `relative` (under `assets/`) from the local content, or
/// `None` when the bridge cannot read at all (use the fetch path).
pub(super) async fn read(relative: &str) -> Option<Result<Vec<u8>, AssetError>> {
    if !available() {
        return None;
    }
    let value = match wasm_bindgen_futures::JsFuture::from(xlqy_local_content_read(relative)).await
    {
        Ok(value) => value,
        Err(_) => return None,
    };
    Some(bytes_of(value))
}

/// Whether the shell unpacks frames of block pictures itself.
pub(super) fn block_frames_available() -> bool {
    static AVAILABLE: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(xlqy_local_block_frames_available);
    *AVAILABLE
}

/// One frame of the block picture `relative` that the shell reads and
/// unpacks on its own threads, still in the page's memory; `None` when the
/// shell cannot give it.
pub(super) async fn block_frame(
    relative: &str,
    (column, row): (u32, u32),
) -> Option<js_sys::Uint8Array> {
    let answer = xlqy_local_block_frame(relative, column, row);
    let value = wasm_bindgen_futures::JsFuture::from(answer).await.ok()?;
    value.dyn_into::<js_sys::Uint8Array>().ok()
}

fn bytes_of(value: JsValue) -> Result<Vec<u8>, AssetError> {
    if value.is_null() || value.is_undefined() {
        return Err(AssetError::MissingFile);
    }
    let array = value
        .dyn_into::<js_sys::Uint8Array>()
        .map_err(|_| AssetError::ReadFailed)?;
    if array.length() as usize > MAX_ASSET_BYTES {
        return Err(AssetError::ReadFailed);
    }
    Ok(array.to_vec())
}
