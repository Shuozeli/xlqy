//! Multi-threaded native browser/Electron PNG & JPEG decoding via
//! `createImageBitmap` + CPU-backed `CanvasRenderingContext2d`.
//!
//! Pure-Rust PNG/JPEG decoding runs synchronously on the single WASM main
//! thread and must be heavily throttled per frame to keep the UI responsive.
//! `createImageBitmap` offloads decompression to Chromium's native C++/SIMD
//! background worker pool across all CPU cores (0 ms WASM decode time); only
//! the brief RGBA readback runs under `budget::run`.

use std::cell::RefCell;

use wasm_bindgen::{JsCast, JsValue};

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

/// Decode encoded image `bytes` (`image/png` or `image/jpeg`) off the WASM
/// main thread using the browser's native C++/SIMD decoder, returning
/// `(width, height, rgba)`. Returns `None` when unsupported or oversized so
/// callers can fall back to the pure-Rust decoder.
pub(super) async fn decode_rgba(bytes: &[u8], mime: &str) -> Option<(u32, u32, Vec<u8>)> {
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

    let rgba = super::budget::run(|| readback_bitmap(&bitmap, width, height)).await;
    bitmap.close();
    rgba.filter(|pixels| pixels.len() == rgba_bytes)
        .map(|pixels| (width, height, pixels))
}
