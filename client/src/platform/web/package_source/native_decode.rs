//! Multi-threaded native browser/Electron PNG, JPEG & WebP decoding via
//! `createImageBitmap` + a CPU-backed 2D canvas readback.
//!
//! Pure-Rust PNG/JPEG decoding runs synchronously on the single WASM main
//! thread and must be heavily throttled per frame to keep the UI responsive.
//! `createImageBitmap` offloads decompression to Chromium's native decoder.
//!
//! The RGBA readback (`drawImage` + `getImageData`) used to run on the main
//! thread too: one call per image, up to 64 MiB for a large sheet, so a
//! single sheet could take a whole frame or several (the hitches while
//! walking into new areas). It now runs in a small Web Worker on an
//! `OffscreenCanvas`; the main thread only copies the finished pixels into
//! WASM memory in budgeted chunks. Pages without workers or
//! `OffscreenCanvas` keep the main-thread readback below.

use std::cell::RefCell;

use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::{JsCast, JsValue};

use super::budget::Lane;

#[wasm_bindgen(inline_js = r#"
// Worker body: decode + read back one image, transfer the pixels.
const SOURCE = `
self.onmessage = async (event) => {
  const { id, bytes, mime, maxEdge, maxBytes } = event.data;
  try {
    // The same defaults as the main-thread path, so pixels are identical.
    const bitmap = await createImageBitmap(new Blob([bytes], { type: mime }));
    const w = bitmap.width;
    const h = bitmap.height;
    if (!w || !h || w > maxEdge || h > maxEdge || w * h * 4 > maxBytes) {
      bitmap.close();
      self.postMessage({ id, ok: false });
      return;
    }
    const canvas = new OffscreenCanvas(w, h);
    const ctx = canvas.getContext("2d", { willReadFrequently: true });
    ctx.drawImage(bitmap, 0, 0);
    bitmap.close();
    const data = ctx.getImageData(0, 0, w, h).data;
    self.postMessage({ id, ok: true, w, h, data: data.buffer }, [data.buffer]);
  } catch (error) {
    self.postMessage({ id, ok: false });
  }
};`;

let workers = null;
let next = 0;
let seq = 0;
const pending = new Map();

function start() {
  if (workers !== null) return workers.length > 0;
  workers = [];
  try {
    if (typeof Worker !== "function" || typeof OffscreenCanvas !== "function") return false;
    const url = URL.createObjectURL(new Blob([SOURCE], { type: "text/javascript" }));
    const count = Math.max(1, Math.min(2, (navigator.hardwareConcurrency || 2) - 1));
    for (let i = 0; i < count; i += 1) {
      const worker = new Worker(url);
      worker.onmessage = (event) => {
        const reply = event.data;
        const resolve = pending.get(reply.id);
        pending.delete(reply.id);
        if (resolve) resolve(reply.ok ? reply : { ok: false });
      };
      worker.onerror = () => {
        // A broken worker: every waiting decode falls back to the main thread.
        for (const resolve of pending.values()) resolve(null);
        pending.clear();
        workers = [];
      };
      workers.push(worker);
    }
  } catch (error) {
    workers = [];
  }
  return workers.length > 0;
}

// Resolves to {ok:true,w,h,data:ArrayBuffer}, {ok:false} (decoded but
// unsupported or oversized), or null (no worker: use the main thread).
export function xlqy_decode_in_worker(bytes, mime, maxEdge, maxBytes) {
  if (!start()) return Promise.resolve(null);
  const id = (seq += 1);
  // `bytes` views WASM memory; post a copy the worker may own.
  const copy = bytes.slice();
  const worker = workers[next % workers.length];
  next += 1;
  return new Promise((resolve) => {
    pending.set(id, resolve);
    worker.postMessage({ id, bytes: copy, mime, maxEdge, maxBytes }, [copy.buffer]);
  });
}
"#)]
extern "C" {
    fn xlqy_decode_in_worker(
        bytes: &[u8],
        mime: &str,
        max_edge: u32,
        max_bytes: u32,
    ) -> js_sys::Promise;
}

/// Bytes copied from a worker's pixel buffer into WASM memory per budgeted
/// step (a memcpy; 4 MiB is well under a millisecond on a desktop CPU).
const COPY_STEP_BYTES: u32 = 4 * 1024 * 1024;

enum WorkerDecode {
    /// No worker on this page: read back on the main thread.
    Unavailable,
    /// The worker could not decode it (unsupported or oversized).
    Declined,
    Decoded(u32, u32, Vec<u8>),
}

async fn decode_in_worker(bytes: &[u8], mime: &str, lane: Lane) -> WorkerDecode {
    let max_bytes = u32::try_from(MAX_NATIVE_RGBA_BYTES).unwrap_or(u32::MAX);
    let promise = xlqy_decode_in_worker(bytes, mime, MAX_NATIVE_DIM, max_bytes);
    let Ok(reply) = wasm_bindgen_futures::JsFuture::from(promise).await else {
        return WorkerDecode::Unavailable;
    };
    if reply.is_null() || reply.is_undefined() {
        return WorkerDecode::Unavailable;
    }
    let field = |name: &str| js_sys::Reflect::get(&reply, &JsValue::from_str(name)).ok();
    if field("ok").and_then(|ok| ok.as_bool()) != Some(true) {
        return WorkerDecode::Declined;
    }
    let size = |name: &str| field(name).and_then(|v| v.as_f64()).map(|v| v as u32);
    let (Some(width), Some(height)) = (size("w"), size("h")) else {
        return WorkerDecode::Declined;
    };
    let Some(buffer) = field("data").and_then(|v| v.dyn_into::<js_sys::ArrayBuffer>().ok()) else {
        return WorkerDecode::Declined;
    };
    let pixels = js_sys::Uint8Array::new(&buffer);
    let total = pixels.length();
    if u64::from(total) != u64::from(width) * u64::from(height) * 4 {
        return WorkerDecode::Declined;
    }
    let mut rgba = vec![0u8; total as usize];
    let mut offset = 0u32;
    while offset < total {
        let end = total.min(offset + COPY_STEP_BYTES);
        super::budget::run_in(lane, || {
            pixels
                .subarray(offset, end)
                .copy_to(&mut rgba[offset as usize..end as usize]);
        })
        .await;
        offset = end;
    }
    WorkerDecode::Decoded(width, height, rgba)
}

/// Maximum single-axis dimension decoded via the scratch 2D canvas (still
/// bounded by `MAX_NATIVE_RGBA_BYTES = 64 MiB`). Wide multi-direction sprite
/// sheets up to 8192 px decode via Chromium's multi-threaded C++/SIMD pool
/// instead of falling back to single-threaded WASM PNG inflate.
const MAX_NATIVE_DIM: u32 = 8192;
/// Maximum RGBA byte size decoded via the scratch 2D canvas (64 MiB).
const MAX_NATIVE_RGBA_BYTES: usize = 64 * 1024 * 1024;
/// Reset the scratch canvas to 1x1 after decoding images larger than this edge
/// so transient large frames never hold memory between decodes.
const RETAINED_CANVAS_EDGE: u32 = 1024;

struct ScratchCanvas {
    canvas: web_sys::HtmlCanvasElement,
    ctx: web_sys::CanvasRenderingContext2d,
}

thread_local! {
    static SCRATCH: RefCell<Option<ScratchCanvas>> = const { RefCell::new(None) };
}

fn with_scratch<T>(f: impl FnOnce(&ScratchCanvas) -> Option<T>) -> Option<T> {
    SCRATCH.with(|slot| {
        let mut borrow = slot.borrow_mut();
        if borrow.is_none() {
            let document = web_sys::window()?.document()?;
            let canvas = document
                .create_element("canvas")
                .ok()?
                .dyn_into::<web_sys::HtmlCanvasElement>()
                .ok()?;
            let options = js_sys::Object::new();
            let _ = js_sys::Reflect::set(
                &options,
                &JsValue::from_str("willReadFrequently"),
                &JsValue::TRUE,
            );
            let ctx = canvas
                .get_context_with_context_options("2d", &options)
                .ok()??
                .dyn_into::<web_sys::CanvasRenderingContext2d>()
                .ok()?;
            *borrow = Some(ScratchCanvas { canvas, ctx });
        }
        let scratch = borrow.as_ref()?;
        f(scratch)
    })
}

fn readback_bitmap(bitmap: &web_sys::ImageBitmap, width: u32, height: u32) -> Option<Vec<u8>> {
    with_scratch(|scratch| {
        let same_size = scratch.canvas.width() == width && scratch.canvas.height() == height;
        if same_size {
            scratch
                .ctx
                .clear_rect(0.0, 0.0, f64::from(width), f64::from(height));
        } else {
            scratch.canvas.set_width(width);
            scratch.canvas.set_height(height);
        }
        scratch
            .ctx
            .draw_image_with_image_bitmap(bitmap, 0.0, 0.0)
            .ok()?;
        let data = scratch
            .ctx
            .get_image_data(0.0, 0.0, f64::from(width), f64::from(height))
            .ok()?;
        if width > RETAINED_CANVAS_EDGE || height > RETAINED_CANVAS_EDGE {
            scratch.canvas.set_width(1);
            scratch.canvas.set_height(1);
        }
        Some(data.data().0)
    })
}

/// The media type of a picture, by its first bytes.
pub(super) fn media_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

/// Decode encoded image `bytes` (of a [`media_type`]) off the WASM
/// main thread using the browser's native C++/SIMD decoder, returning
/// `(width, height, rgba)`. Returns `None` when unsupported or oversized so
/// callers can fall back to the pure-Rust decoder.
/// `lane` is the budget queue of the main-thread copies (`budget::Lane`).
pub(super) async fn decode_rgba(bytes: &[u8], mime: &str, lane: Lane) -> Option<(u32, u32, Vec<u8>)> {
    match decode_in_worker(bytes, mime, lane).await {
        WorkerDecode::Decoded(width, height, rgba) => return Some((width, height, rgba)),
        WorkerDecode::Declined => return None,
        WorkerDecode::Unavailable => {}
    }
    let window = web_sys::window()?;
    let array = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::of1(&array);
    let bag = web_sys::BlobPropertyBag::new();
    bag.set_type(mime);
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &bag).ok()?;
    let promise = window.create_image_bitmap_with_blob(&blob).ok()?;
    let value = wasm_bindgen_futures::JsFuture::from(promise).await.ok()?;
    let bitmap = value.dyn_into::<web_sys::ImageBitmap>().ok()?;

    let width = bitmap.width();
    let height = bitmap.height();
    let rgba_bytes = usize::try_from(width)
        .ok()
        .and_then(|w| w.checked_mul(usize::try_from(height).ok()?))
        .and_then(|px| px.checked_mul(4));
    let Some(rgba_bytes) = rgba_bytes else {
        bitmap.close();
        return None;
    };
    if width == 0
        || height == 0
        || width > MAX_NATIVE_DIM
        || height > MAX_NATIVE_DIM
        || rgba_bytes > MAX_NATIVE_RGBA_BYTES
    {
        bitmap.close();
        return None;
    }

    let rgba = super::budget::run_in(lane, || readback_bitmap(&bitmap, width, height)).await;
    bitmap.close();
    rgba.filter(|pixels| pixels.len() == rgba_bytes)
        .map(|pixels| (width, height, pixels))
}
