//! A time limit for browser storage. IndexedDB may never answer (seen on
//! iPad Safari 27: neither success nor error), and a login or a file load
//! that waits for it then stands still forever.

use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;

use wasm_bindgen::JsValue;

/// The answer of `work`, or `None` when it takes longer than `ms`. The work
/// is not cancelled: a late answer is dropped, and its handlers stay alive.
pub(super) async fn within<T: 'static>(
    ms: i32,
    work: impl Future<Output = T> + 'static,
) -> Option<T> {
    let answer = Rc::new(RefCell::new(None));
    let slot = Rc::clone(&answer);
    let mut work = Some(async move {
        let value = work.await;
        *slot.borrow_mut() = Some(value);
    });
    let first = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
        if let Some(work) = work.take() {
            wasm_bindgen_futures::spawn_local(async move {
                work.await;
                let _ = resolve.call0(&JsValue::UNDEFINED);
            });
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(first).await;
    let value = answer.borrow_mut().take();
    value
}
