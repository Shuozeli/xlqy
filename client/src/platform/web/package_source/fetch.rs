//! One HTTP GET of a package file, classified for the retry policy. Every
//! request has a deadline covering headers and body: a stalled connection
//! (a lossy path that stops delivering without closing) is aborted and
//! counted as a transient failure, so the retry can move to a mirror origin.

use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;

use crate::package_assets::stream::retry::{classify, Outcome};
use crate::package_assets::MAX_ASSET_BYTES;

pub(super) enum Fetched {
    Bytes(Vec<u8>),
    Failed(Outcome),
}

/// Aborts the request when dropped late or when the deadline passes.
struct Deadline {
    window: web_sys::Window,
    handle: i32,
    _abort: Closure<dyn FnMut()>,
}

impl Deadline {
    fn start(
        window: &web_sys::Window,
        controller: &web_sys::AbortController,
        ms: u32,
    ) -> Option<Self> {
        let controller = controller.clone();
        let abort = Closure::<dyn FnMut()>::new(move || controller.abort());
        let handle = window
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                abort.as_ref().unchecked_ref(),
                ms.min(i32::MAX as u32) as i32,
            )
            .ok()?;
        Some(Self {
            window: window.clone(),
            handle,
            _abort: abort,
        })
    }
}

impl Drop for Deadline {
    fn drop(&mut self) {
        self.window.clear_timeout_with_handle(self.handle);
    }
}

pub(super) async fn get(url: &str, deadline_ms: u32) -> Fetched {
    let Some(window) = web_sys::window() else {
        return Fetched::Failed(Outcome::Rejected);
    };
    let controller = web_sys::AbortController::new().ok();
    let init = web_sys::RequestInit::new();
    let _deadline = controller.as_ref().and_then(|controller| {
        init.set_signal(Some(&controller.signal()));
        Deadline::start(&window, controller, deadline_ms)
    });
    let request = window.fetch_with_str_and_init(url, &init);
    let response = match wasm_bindgen_futures::JsFuture::from(request).await {
        Ok(value) => value,
        // Network failure or the deadline aborted it.
        Err(_) => return Fetched::Failed(Outcome::Transient),
    };
    let Ok(response) = response.dyn_into::<web_sys::Response>() else {
        return Fetched::Failed(Outcome::Rejected);
    };
    let outcome = classify(Some(response.status()));
    if outcome != Outcome::Ok {
        return Fetched::Failed(outcome);
    }
    let Ok(buffer) = response.array_buffer() else {
        return Fetched::Failed(Outcome::Transient);
    };
    let Ok(value) = wasm_bindgen_futures::JsFuture::from(buffer).await else {
        // The body stream broke mid-transfer or the deadline aborted it.
        return Fetched::Failed(Outcome::Transient);
    };
    let array = js_sys::Uint8Array::new(&value);
    if array.length() as usize > MAX_ASSET_BYTES {
        return Fetched::Failed(Outcome::Rejected);
    }
    Fetched::Bytes(array.to_vec())
}
